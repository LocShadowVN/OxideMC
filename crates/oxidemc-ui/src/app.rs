use crate::i18n::I18n;
use crate::theme::{Palette, iced_theme, page_bg};
use crate::views;
use chrono::Utc;
use iced::widget::{column, container, image, row, text, text_editor};
use iced::{Element, Length, Subscription, Task, Theme};
use oxidemc_boost::{
    BoostPreset, HardwareProfile, OxideStackReport, apply_launch_safe_tweaks,
    apply_plan_to_launch_spec, build_runtime_plan_with_options, install_oxide_fps_stack,
    invalidate_aot_cache, locate_companion_mod_jar, locate_native_bridge_lib, recommended_preset,
    recommended_window_size, sync_companion_mod_for_mc,
};
use oxidemc_core::auth::{
    Account, AccountStore, DeviceCodeResponse, DevicePollStatus, poll_microsoft_device_flow,
    refresh_microsoft_account, start_microsoft_device_flow,
};
use oxidemc_core::config::{Language, LauncherConfig, ThemeMode, UpdateChannel};
use oxidemc_core::crash::{CrashDiagnosis, analyze_crash_report_file, analyze_logs_localized};
use oxidemc_core::curseforge::{
    CfModpackImportReport, ModpackArchiveKind, detect_modpack_archive_kind,
    install_curseforge_zip_from_file, install_mod_with_deps as cf_install_mod_with_deps,
    install_modpack_from_project as cf_install_modpack_from_project,
    resolve_api_key as cf_resolve_api_key, search_projects as cf_search_projects,
};
use oxidemc_core::download::{DownloadProgress, fetch_cached_image_bytes};
use oxidemc_core::instance::{
    BackupArchive, ContentKind, InstalledFile, Instance, InstanceManager, ModLoader, WorldInfo,
};
use oxidemc_core::java::{
    JavaRuntime, RuntimeHealthReport, audit_runtime_dependencies, discover_java_runtimes,
    install_adoptium_jre,
};
use oxidemc_core::loaders::fetch_loader_versions;
use oxidemc_core::minecraft::{
    GameLogEntry, VersionManifest, fetch_version_manifest, latest_crash_report,
    latest_crash_report_since, prepare_launch, repair_instance_files, spawn_minecraft,
};
use oxidemc_core::modrinth::{
    InstallReport, ModrinthHit, ModrinthVersion, ProjectType, SearchQuery, SortOrder, UpdateReport,
    export_instance_to_mrpack, get_project_versions, install_mrpack_from_file,
    install_mrpack_from_project, install_project_with_deps, search_projects, update_all_content,
};
use oxidemc_core::preflight::run_launch_preflight;
use oxidemc_core::updater::{
    UpdateInfo, UpdateInstallOutcome, check_for_updates_for_channel, download_update_installer,
    install_update_and_restart,
};
use oxidemc_core::{LauncherContext, build_http_client};
use oxidemc_native::benchmark::{NativeBenchmarkReport, run_self_benchmark};
use oxidemc_script::{
    AutomationScript, ScriptExecutionResult, ScriptHook, ScriptStore, VisualAction,
    builtin_templates, compile_visual_actions_to_rhai, run_hook, run_script,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Instances,
    Modrinth,
    Automation,
    Accounts,
    Console,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentSource {
    Modrinth,
    CurseForge,
}

impl ContentSource {
    pub const ALL: &'static [ContentSource] = &[ContentSource::Modrinth, ContentSource::CurseForge];

    pub fn display_name(&self) -> &'static str {
        match self {
            ContentSource::Modrinth => "Modrinth",
            ContentSource::CurseForge => "CurseForge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceSubTab {
    Mods,
    Shaders,
    ResourcePacks,
    Worlds,
}

impl InstanceSubTab {
    pub fn content_kind(&self) -> Option<ContentKind> {
        match self {
            InstanceSubTab::Mods => Some(ContentKind::Mod),
            InstanceSubTab::Shaders => Some(ContentKind::Shader),
            InstanceSubTab::ResourcePacks => Some(ContentKind::ResourcePack),
            InstanceSubTab::Worlds => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFilter {
    All,
    System,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualActionKind {
    BackupWorlds,
    UpdateAllMods,
    InstallModrinthMod,
    ToggleMod,
    SetRam,
    SetJvmArgs,
    WriteOption,
    SyncDirectory,
    LogMessage,
}

impl VisualActionKind {
    pub const ALL: &'static [VisualActionKind] = &[
        VisualActionKind::BackupWorlds,
        VisualActionKind::UpdateAllMods,
        VisualActionKind::InstallModrinthMod,
        VisualActionKind::ToggleMod,
        VisualActionKind::SetRam,
        VisualActionKind::SetJvmArgs,
        VisualActionKind::WriteOption,
        VisualActionKind::SyncDirectory,
        VisualActionKind::LogMessage,
    ];

    pub fn label(&self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::BackupWorlds, Language::En) => "Backup Worlds (ZIP)",
            (Self::UpdateAllMods, Language::En) => "Update All Modrinth Mods",
            (Self::InstallModrinthMod, Language::En) => "Install Modrinth Mod (slug)",
            (Self::ToggleMod, Language::En) => "Enable / Disable Mod (.jar)",
            (Self::SetRam, Language::En) => "Set Instance RAM",
            (Self::SetJvmArgs, Language::En) => "Set JVM Args",
            (Self::WriteOption, Language::En) => "Write options.txt / properties",
            (Self::SyncDirectory, Language::En) => "Sync Local Directory",
            (Self::LogMessage, Language::En) => "Write Log Message",
            (Self::BackupWorlds, Language::Vi) => "Sao lưu Thế giới (ZIP)",
            (Self::UpdateAllMods, Language::Vi) => "Cập nhật tất cả Mod Modrinth",
            (Self::InstallModrinthMod, Language::Vi) => "Cài Mod từ Modrinth (slug)",
            (Self::ToggleMod, Language::Vi) => "Bật / Tắt Mod (.jar)",
            (Self::SetRam, Language::Vi) => "Đặt RAM cho Instance",
            (Self::SetJvmArgs, Language::Vi) => "Đặt JVM Args",
            (Self::WriteOption, Language::Vi) => "Ghi cấu hình options.txt / properties",
            (Self::SyncDirectory, Language::Vi) => "Đồng bộ thư mục cục bộ",
            (Self::LogMessage, Language::Vi) => "Ghi thông báo Log",
        }
    }
}

impl std::fmt::Display for VisualActionKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label(Language::En))
    }
}

#[derive(Debug, Clone)]
pub enum StatusKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct StatusBanner {
    pub kind: StatusKind,
    pub text: String,
}

pub type GameExitEvent = (String, Option<i32>, u64);

pub struct RunningHandle {
    pub instance_id: String,
    pub instance_name: String,
    pub started_at: Instant,
    pub started_wall: std::time::SystemTime,
    pub log_start_idx: usize,
    pub kill_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Navigation & global UI
    SelectTab(NavTab),
    DismissBanner,
    PollTick,

    // Manifest & versions
    ManifestLoaded(Result<VersionManifest, String>),
    LoaderVersionsLoaded(Result<Vec<String>, String>),

    // Instances
    SelectInstance(String),
    InstanceSearchChanged(String),
    ToggleCreateForm,
    NewInstNameChanged(String),
    NewInstVersionSelected(String),
    NewInstLoaderSelected(ModLoader),
    NewInstLoaderVerSelected(String),
    ToggleShowSnapshots(bool),
    CreateInstanceSubmit,
    DuplicateInstance(String),
    RequestDeleteInstance(String),
    CancelDeleteInstance,
    DeleteInstance(String),
    ToggleEditInstance,
    ToggleJvmConfig,
    EditInstNameChanged(String),
    EditInstVersionSelected(String),
    EditInstLoaderSelected(ModLoader),
    EditInstLoaderVerChanged(String),
    EditInstJavaPathChanged(String),
    EditInstWidthChanged(String),
    EditInstHeightChanged(String),
    EditInstFullscreenToggled(bool),
    SaveInstanceProfile,
    RepairInstance(String),
    RepairInstanceFinished(Result<String, String>),
    OpenInstanceFolder(String),
    SelectInstanceSubTab(InstanceSubTab),
    ModFilterChanged(String),
    ToggleContentFile(String),
    RemoveContentFile(String),
    BackupSingleWorld(String),
    DeleteWorld(String),
    RestoreWorldBackup(PathBuf),
    RestoreBackupFinished(Result<String, String>),
    InstanceRamMinChanged(u32),
    InstanceRamMaxChanged(u32),
    InstanceJvmArgsChanged(String),
    SaveInstanceSettings,
    BackupInstanceWorlds(String),
    BackupFinished(Result<String, String>),
    UpdateInstanceMods(String),
    ModsUpdated(Result<(Instance, UpdateReport), String>),
    ToggleInstanceOxideBoost(bool),
    ApplyOxideBoostStack(String),
    ApplyLowEndPreset(String),
    DismissHardwareTip,
    ApplyResolutionPreset(Option<u32>, Option<u32>),
    ApplyRamPreset(u32, u32),
    OxideBoostStackFinished(Result<(Instance, OxideStackReport), String>),
    ImportMrpackPathChanged(String),
    ImportLocalMrpackSubmit,
    FileDropped(PathBuf),
    ExportInstanceMrpack(String),
    ExportMrpackFinished(Result<String, String>),
    JumpToModrinthForInstance,
    ImageLoaded {
        key: String,
        bytes: Option<Vec<u8>>,
    },
    BoostPresetSelected(BoostPreset),

    // Launch & Process lifecycle
    LaunchInstance(String),
    LaunchInstanceSafeMode(String),
    StopRunningGame,
    GameLaunchReady(Result<(String, String), String>),
    GameExited {
        instance_id: String,
        code: Option<i32>,
        elapsed_secs: u64,
    },

    // Content browser (Modrinth & CurseForge)
    ContentSourceChanged(ContentSource),
    CurseForgeApiKeyChanged(String),
    ModrinthTypeChanged(ProjectType),
    ModrinthQueryChanged(String),
    ModrinthSortChanged(SortOrder),
    ModrinthCategoryChanged(Option<String>),
    ModrinthFilterByInstanceToggled(bool),
    ModrinthSearchSubmit,
    ModrinthPrevPage,
    ModrinthNextPage,
    ModrinthSearchResult(Result<(Vec<ModrinthHit>, u32), String>),
    InspectModrinthVersions(ModrinthHit),
    ModrinthVersionsLoaded(Result<Vec<ModrinthVersion>, String>),
    CloseVersionInspector,
    InstallSpecificModrinthVersion {
        project_id: String,
        title: String,
        version_id: String,
    },
    ModrinthInstallHit(ModrinthHit),
    ModrinthInstallFinished {
        project_id: String,
        result: Result<(Instance, InstallReport), String>,
    },
    ModrinthModpackFinished {
        project_id: String,
        result: Result<Instance, String>,
    },
    CurseForgeModpackFinished {
        project_id: String,
        result: Result<CfModpackImportReport, String>,
    },

    // Automation & Rhai scripts
    SelectScript(String),
    NewScript,
    ImportTemplate(usize),
    ToggleScriptEnabled(String, bool),
    ScriptNameChanged(String),
    ScriptDescChanged(String),
    ScriptHookSelected(ScriptHook),
    ScriptTargetSelected(String),
    ScriptCodeAction(text_editor::Action),
    SaveCurrentScript,
    DeleteCurrentScript,
    RunCurrentScript,
    ScriptExecuted(ScriptExecutionResult),
    ToggleVisualBuilder,
    VisualActionKindSelected(VisualActionKind),
    VisualArg1Changed(String),
    VisualArg2Changed(String),
    VisualArg3Changed(String),
    AddVisualAction,
    RemoveVisualAction(usize),
    CompileVisualToCode,

    // Accounts
    OfflineUsernameChanged(String),
    AddOfflineAccount,
    StartMicrosoftAuth,
    MicrosoftDeviceCodeReady(Result<DeviceCodeResponse, String>),
    MicrosoftPollTick,
    MicrosoftPollResult(Result<DevicePollStatus, String>),
    CancelMicrosoftAuth,
    OpenUrl(String),
    SelectAccount(String),
    RemoveAccount(String),
    RefreshMicrosoftAccount(String),
    AccountRefreshed(Result<Account, String>),

    // Console
    ConsoleFilterChanged(LogFilter),
    ConsoleSearchChanged(String),
    OpenConsoleErrors,
    DismissCrashDiagnosis,
    AnalyzeCrashNow,
    OpenLatestCrashReport,
    CopyConsoleLogs,
    ClearConsole,

    // Settings & Java
    LanguageSelected(Language),
    ToggleThemeMode,
    DefaultMinRamChanged(u32),
    DefaultMaxRamChanged(u32),
    DefaultJvmArgsChanged(String),
    DownloadConcurrencyChanged(usize),
    AutoDownloadJavaToggled(bool),
    CustomJavaPathChanged(String),
    AutoOpenConsoleToggled(bool),
    EnableAotCacheToggled(bool),
    AutoSyncCompanionToggled(bool),
    AutoCheckUpdatesToggled(bool),
    UpdateChannelSelected(UpdateChannel),
    CheckForUpdatesNow,
    UpdateCheckFinished(Result<Option<UpdateInfo>, String>),
    DownloadAndInstallUpdate,
    UpdateInstallFinished(Result<UpdateInstallOutcome, String>),
    RunHooksToggled(bool),
    SaveGlobalSettings,
    ToggleAdvancedSettings,
    RefreshJavaRuntimes,
    JavaRuntimesLoaded(Vec<JavaRuntime>, Vec<RuntimeHealthReport>, bool),
    DownloadJavaRuntime(u32),
    JavaDownloadFinished(Result<JavaRuntime, String>),
    RunNativeBenchmark,
    NativeBenchmarkFinished(NativeBenchmarkReport),
    OpenDataDir,
}

pub struct OxideApp {
    pub ctx: LauncherContext,
    pub config: LauncherConfig,
    pub accounts: AccountStore,
    pub instances: Vec<Instance>,
    pub selected_instance_id: Option<String>,
    pub active_tab: NavTab,
    pub banner: Option<StatusBanner>,

    // Shared async event bridges (progress & real-time game logs)
    pub log_tx: mpsc::UnboundedSender<GameLogEntry>,
    pub log_rx: Arc<Mutex<mpsc::UnboundedReceiver<GameLogEntry>>>,
    pub progress_tx: mpsc::UnboundedSender<DownloadProgress>,
    pub progress_rx: Arc<Mutex<mpsc::UnboundedReceiver<DownloadProgress>>>,
    pub game_exit_tx: mpsc::UnboundedSender<GameExitEvent>,
    pub game_exit_rx: Arc<Mutex<mpsc::UnboundedReceiver<GameExitEvent>>>,

    // Live activity
    pub active_progress: Option<DownloadProgress>,
    pub busy_launch: bool,
    pub running_game: Option<RunningHandle>,
    pub logs: Vec<GameLogEntry>,
    pub crash_diagnosis: Option<CrashDiagnosis>,
    pub console_filter: LogFilter,
    pub console_search: String,

    // Versions & Instance creation
    pub manifest: Option<VersionManifest>,
    pub show_snapshots: bool,
    pub show_create_form: bool,
    pub new_inst_name: String,
    pub new_inst_mc_version: String,
    pub new_inst_loader: ModLoader,
    pub available_loader_versions: Vec<String>,
    pub new_inst_loader_version: Option<String>,

    // Instance detail view
    pub instance_search: String,
    pub confirm_delete_instance: Option<String>,
    pub show_edit_instance: bool,
    pub show_jvm_config: bool,
    pub edit_inst_name: String,
    pub edit_inst_mc_version: String,
    pub edit_inst_loader: ModLoader,
    pub edit_inst_loader_version: String,
    pub edit_inst_java_path: String,
    pub edit_inst_width: String,
    pub edit_inst_height: String,
    pub edit_inst_fullscreen: bool,
    pub busy_repair: bool,
    pub updating_mods: bool,
    pub instance_sub_tab: InstanceSubTab,
    pub installed_files: Vec<InstalledFile>,
    pub mod_filter_query: String,
    pub instance_worlds: Vec<WorldInfo>,
    pub instance_backups: Vec<BackupArchive>,
    pub edit_inst_min_ram: u32,
    pub edit_inst_max_ram: u32,
    pub edit_inst_jvm_args: String,

    // Content browser (Modrinth + CurseForge)
    pub content_source: ContentSource,
    pub modrinth_type: ProjectType,
    pub modrinth_query: String,
    pub modrinth_sort: SortOrder,
    pub modrinth_category: Option<String>,
    pub modrinth_filter_instance: bool,
    pub modrinth_loading: bool,
    pub modrinth_offset: u32,
    pub modrinth_hits: Vec<ModrinthHit>,
    pub modrinth_total: u32,
    pub installing_projects: HashSet<String>,
    pub inspecting_project: Option<ModrinthHit>,
    pub inspecting_versions: Vec<ModrinthVersion>,
    pub loading_versions: bool,

    // Automation Studio (Rhai + Visual Rules)
    pub script_store: ScriptStore,
    pub selected_script_id: Option<String>,
    pub script_editor_content: text_editor::Content,
    pub script_running: bool,
    pub last_script_result: Option<ScriptExecutionResult>,
    pub show_visual_builder: bool,
    pub visual_kind: VisualActionKind,
    pub visual_arg1: String,
    pub visual_arg2: String,
    pub visual_arg3: String,
    pub templates: Vec<AutomationScript>,

    // Accounts & Microsoft Device Flow
    pub offline_username_input: String,
    pub ms_device_flow: Option<DeviceCodeResponse>,
    pub ms_auth_busy: bool,

    // Settings, Hardware & Java
    pub hardware: HardwareProfile,
    pub native_bridge_path: Option<PathBuf>,
    pub companion_mod_path: Option<PathBuf>,
    pub custom_java_input: String,
    pub java_runtimes: Vec<JavaRuntime>,
    pub java_health: Vec<RuntimeHealthReport>,
    pub downloading_java: Option<u32>,
    pub boosting_fps: bool,
    pub dismissed_hardware_tip: bool,
    pub show_advanced_settings: bool,
    pub benchmark_running: bool,
    pub last_benchmark: Option<NativeBenchmarkReport>,
    pub checking_updates: bool,
    pub updating_app: bool,
    pub available_update: Option<UpdateInfo>,
    pub mrpack_import_path: String,
    pub image_cache: HashMap<String, image::Handle>,
    pub pending_images: HashSet<String>,
}

impl OxideApp {
    pub fn boot() -> (Self, Task<Message>) {
        let ctx = LauncherContext::new_default().unwrap_or_else(|_| {
            let paths =
                oxidemc_core::paths::LauncherPaths::new(std::path::PathBuf::from("./oxidemc-data"));
            let _ = paths.ensure_all();
            LauncherContext {
                paths,
                http: build_http_client().expect("HTTP client"),
            }
        });

        let config_existed = ctx.paths.config_file().exists();
        let mut config = LauncherConfig::load(&ctx.paths.config_file()).unwrap_or_default();
        let accounts = AccountStore::load(&ctx.paths.accounts_file()).unwrap_or_default();
        let instances = InstanceManager::new(&ctx.paths).list().unwrap_or_default();
        let script_store = ScriptStore::load(&ctx.paths).unwrap_or_default();
        let hardware = HardwareProfile::detect();
        if !config_existed && hardware.is_low_end_hardware() {
            config.boost_preset = recommended_preset(&hardware).key().to_string();
            let _ = config.save(&ctx.paths.config_file());
        }
        // Discover Java runtimes asynchronously on background pool so launcher opens instantly (<150ms on Windows/Linux)
        let java_runtimes = Vec::new();
        let java_health = Vec::new();

        let selected_instance_id = config
            .last_selected_instance
            .clone()
            .filter(|id| instances.iter().any(|i| &i.id == id))
            .or_else(|| instances.first().map(|i| i.id.clone()));

        let selected_script_id = script_store.scripts.first().map(|s| s.id.clone());
        let initial_code = script_store
            .scripts
            .first()
            .map(|s| s.code.clone())
            .unwrap_or_else(|| {
                "// Write Rhai code here\nmc.log(\"Hello from OxideMC!\");\n".to_string()
            });
        let script_editor_content = text_editor::Content::with_text(&initial_code);
        let custom_java_input = config
            .custom_java_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let (log_tx, log_rx) = mpsc::unbounded_channel();
        let (progress_tx, progress_rx) = mpsc::unbounded_channel();
        let (game_exit_tx, game_exit_rx) = mpsc::unbounded_channel();

        let _ = log_tx.send(GameLogEntry::system(format!(
            "OxideMC v{} initialized. Data directory: {}",
            oxidemc_core::APP_VERSION,
            ctx.paths.root.display()
        )));

        let mut app = Self {
            ctx,
            config,
            accounts,
            instances,
            selected_instance_id,
            active_tab: NavTab::Instances,
            banner: None,

            log_tx,
            log_rx: Arc::new(Mutex::new(log_rx)),
            progress_tx,
            progress_rx: Arc::new(Mutex::new(progress_rx)),
            game_exit_tx,
            game_exit_rx: Arc::new(Mutex::new(game_exit_rx)),

            active_progress: None,
            busy_launch: false,
            running_game: None,
            logs: Vec::new(),
            crash_diagnosis: None,
            console_filter: LogFilter::All,
            console_search: String::new(),

            manifest: None,
            show_snapshots: false,
            show_create_form: false,
            new_inst_name: String::new(),
            new_inst_mc_version: "26.3".to_string(),
            new_inst_loader: ModLoader::Oxide,
            available_loader_versions: Vec::new(),
            new_inst_loader_version: None,

            instance_search: String::new(),
            confirm_delete_instance: None,
            show_edit_instance: false,
            show_jvm_config: false,
            edit_inst_name: String::new(),
            edit_inst_mc_version: String::new(),
            edit_inst_loader: ModLoader::Oxide,
            edit_inst_loader_version: String::new(),
            edit_inst_java_path: String::new(),
            edit_inst_width: String::new(),
            edit_inst_height: String::new(),
            edit_inst_fullscreen: false,
            busy_repair: false,
            updating_mods: false,
            instance_sub_tab: InstanceSubTab::Mods,
            installed_files: Vec::new(),
            mod_filter_query: String::new(),
            instance_worlds: Vec::new(),
            instance_backups: Vec::new(),
            edit_inst_min_ram: 1024,
            edit_inst_max_ram: 4096,
            edit_inst_jvm_args: String::new(),

            content_source: ContentSource::Modrinth,
            modrinth_type: ProjectType::Mod,
            modrinth_query: String::new(),
            modrinth_sort: SortOrder::Downloads,
            modrinth_category: None,
            modrinth_filter_instance: true,
            modrinth_loading: false,
            modrinth_offset: 0,
            modrinth_hits: Vec::new(),
            modrinth_total: 0,
            installing_projects: HashSet::new(),
            inspecting_project: None,
            inspecting_versions: Vec::new(),
            loading_versions: false,

            script_store,
            selected_script_id,
            script_editor_content,
            script_running: false,
            last_script_result: None,
            show_visual_builder: false,
            visual_kind: VisualActionKind::BackupWorlds,
            visual_arg1: String::new(),
            visual_arg2: String::new(),
            visual_arg3: String::new(),
            templates: builtin_templates(),

            offline_username_input: String::new(),
            ms_device_flow: None,
            ms_auth_busy: false,

            hardware,
            native_bridge_path: locate_native_bridge_lib(),
            companion_mod_path: locate_companion_mod_jar(),
            custom_java_input,
            java_runtimes,
            java_health,
            downloading_java: None,
            boosting_fps: false,
            dismissed_hardware_tip: false,
            show_advanced_settings: false,
            benchmark_running: false,
            last_benchmark: None,
            checking_updates: false,
            updating_app: false,
            available_update: None,
            mrpack_import_path: String::new(),
            image_cache: HashMap::new(),
            pending_images: HashSet::new(),
        };

        app.sync_selected_instance_fields();

        // Background boot tasks: load Mojang manifest + initial Modrinth mods + player head avatars
        let avatar_tasks = app.enqueue_account_avatar_tasks();
        let http1 = app.ctx.http.clone();
        let paths1 = app.ctx.paths.clone();
        let manifest_task = Task::perform(
            async move {
                fetch_version_manifest(&http1, &paths1, false)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::ManifestLoaded,
        );

        let http2 = app.ctx.http.clone();
        let initial_q = app.current_search_query();
        let modrinth_task = Task::perform(
            async move {
                search_projects(&http2, &initial_q)
                    .await
                    .map(|r| (r.hits, r.total_hits))
                    .map_err(|e| e.to_string())
            },
            Message::ModrinthSearchResult,
        );

        let update_task = if app.config.auto_check_updates {
            let http3 = app.ctx.http.clone();
            let channel = app.config.update_channel;
            Task::perform(
                async move {
                    check_for_updates_for_channel(&http3, channel)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::UpdateCheckFinished,
            )
        } else {
            Task::none()
        };

        let runtimes_dir = app.ctx.paths.runtimes_dir();
        let java_scan_task = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let runtimes = discover_java_runtimes(&runtimes_dir);
                    let health = runtimes
                        .iter()
                        .map(|r| audit_runtime_dependencies(&r.path))
                        .collect();
                    (runtimes, health)
                })
                .await
                .unwrap_or_default()
            },
            |(r, h)| Message::JavaRuntimesLoaded(r, h, false),
        );

        (
            app,
            Task::batch([
                manifest_task,
                modrinth_task,
                avatar_tasks,
                update_task,
                java_scan_task,
            ]),
        )
    }

    pub fn title(&self) -> String {
        if let Some(running) = &self.running_game {
            format!("OxideMC — {}", running.instance_name)
        } else {
            "OxideMC".to_string()
        }
    }

    pub fn theme(&self) -> Theme {
        iced_theme(self.config.theme)
    }

    pub fn palette(&self) -> Palette {
        Palette::for_mode(self.config.theme)
    }

    pub fn lang(&self) -> Language {
        self.config.language
    }

    pub fn i18n(&self) -> I18n {
        I18n::new(self.config.language)
    }

    fn has_active_progress_task(&self) -> bool {
        self.busy_launch
            || self.busy_repair
            || self.boosting_fps
            || self.updating_mods
            || !self.installing_projects.is_empty()
            || self.downloading_java.is_some()
            || self.updating_app
    }

    fn clear_progress(&mut self) {
        if let Ok(mut rx) = self.progress_rx.lock() {
            while rx.try_recv().is_ok() {}
        }
        self.active_progress = None;
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let ui_tick = iced::time::every(Duration::from_millis(200)).map(|_| Message::PollTick);
        let file_drop = iced::event::listen_with(|event, _status, _id| {
            if let iced::Event::Window(iced::window::Event::FileDropped(path)) = event {
                Some(Message::FileDropped(path))
            } else {
                None
            }
        });
        if self.ms_device_flow.is_some() {
            let interval = self
                .ms_device_flow
                .as_ref()
                .map(|d| d.interval.max(4))
                .unwrap_or(5);
            let ms_poll = iced::time::every(Duration::from_secs(interval))
                .map(|_| Message::MicrosoftPollTick);
            Subscription::batch([ui_tick, file_drop, ms_poll])
        } else {
            Subscription::batch([ui_tick, file_drop])
        }
    }

    pub fn active_boost_preset(&self) -> BoostPreset {
        BoostPreset::from_key(&self.config.boost_preset)
    }

    pub fn enqueue_image_fetch(&mut self, key: String, url: String) -> Task<Message> {
        if self.image_cache.contains_key(&key) || !self.pending_images.insert(key.clone()) {
            return Task::none();
        }
        let http = self.ctx.http.clone();
        let cache_dir = self.ctx.paths.cache_dir();
        Task::perform(
            async move {
                let bytes = fetch_cached_image_bytes(&http, &cache_dir, &key, &url)
                    .await
                    .ok();
                Message::ImageLoaded { key, bytes }
            },
            |m| m,
        )
    }

    fn enqueue_account_avatar_tasks(&mut self) -> Task<Message> {
        let usernames: Vec<String> = self
            .accounts
            .accounts
            .iter()
            .map(|a| a.username.clone())
            .collect();
        let mut tasks = Vec::new();
        for u in usernames {
            let key = format!("avatar_{u}");
            let url = format!("https://mc-heads.net/avatar/{}/64", urlencoding::encode(&u));
            tasks.push(self.enqueue_image_fetch(key, url));
        }
        Task::batch(tasks)
    }

    fn start_local_mrpack_import(&mut self, path: PathBuf) -> Task<Message> {
        let vi = self.i18n().is_vi();
        if !path.is_file() {
            self.set_banner(
                StatusKind::Error,
                if vi {
                    format!("Không tìm thấy tệp Modpack: {}", path.display())
                } else {
                    format!("Modpack file not found: {}", path.display())
                },
            );
            return Task::none();
        }
        let archive_kind = match detect_modpack_archive_kind(&path) {
            Ok(k) => k,
            Err(e) => {
                self.set_banner(StatusKind::Error, e.to_string());
                return Task::none();
            }
        };
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("modpack")
            .to_string();
        self.installing_projects.insert(label.clone());
        self.set_banner(
            StatusKind::Info,
            if vi {
                format!("Đang nhập Modpack cục bộ '{label}'...")
            } else {
                format!("Importing local Modpack '{label}'...")
            },
        );
        let http = self.ctx.http.clone();
        let paths = self.ctx.paths.clone();
        let concurrency = self.config.download_concurrency;
        let progress_tx = self.progress_tx.clone();
        let cf_key = self.config.curseforge_api_key.clone();
        match archive_kind {
            ModpackArchiveKind::ModrinthMrpack => Task::perform(
                async move {
                    let res = install_mrpack_from_file(
                        &http,
                        &paths,
                        &path,
                        None,
                        concurrency,
                        Some(progress_tx),
                    )
                    .await
                    .map_err(|e| e.to_string());
                    Message::ModrinthModpackFinished {
                        project_id: label,
                        result: res,
                    }
                },
                |m| m,
            ),
            ModpackArchiveKind::CurseForgeZip => Task::perform(
                async move {
                    let res = install_curseforge_zip_from_file(
                        &http,
                        Some(cf_key.as_str()),
                        &paths,
                        &path,
                        None,
                        concurrency,
                        Some(progress_tx),
                    )
                    .await
                    .map_err(|e| e.to_string());
                    Message::CurseForgeModpackFinished {
                        project_id: label,
                        result: res,
                    }
                },
                |m| m,
            ),
        }
    }

    pub fn selected_instance(&self) -> Option<&Instance> {
        let id = self.selected_instance_id.as_deref()?;
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn selected_script(&self) -> Option<&AutomationScript> {
        let id = self.selected_script_id.as_deref()?;
        self.script_store.scripts.iter().find(|s| s.id == id)
    }

    fn selected_script_mut(&mut self) -> Option<&mut AutomationScript> {
        let id = self.selected_script_id.clone()?;
        self.script_store.scripts.iter_mut().find(|s| s.id == id)
    }

    pub fn push_log(&mut self, entry: GameLogEntry) {
        self.logs.push(entry);
        if self.logs.len() > 2500 {
            let excess = self.logs.len() - 2000;
            self.logs.drain(0..excess);
        }
    }

    fn set_banner(&mut self, kind: StatusKind, text: impl Into<String>) {
        let s = text.into();
        self.push_log(GameLogEntry::system(s.clone()));
        self.banner = Some(StatusBanner { kind, text: s });
    }

    fn reload_instances(&mut self) {
        if let Ok(list) = InstanceManager::new(&self.ctx.paths).list() {
            self.instances = list;
        }
        if let Some(sel) = &self.selected_instance_id {
            if !self.instances.iter().any(|i| &i.id == sel) {
                self.selected_instance_id = self.instances.first().map(|i| i.id.clone());
            }
        } else {
            self.selected_instance_id = self.instances.first().map(|i| i.id.clone());
        }
        self.sync_selected_instance_fields();
    }

    fn sync_selected_instance_fields(&mut self) {
        if let Some(inst) = self.selected_instance().cloned() {
            let mgr = InstanceManager::new(&self.ctx.paths);
            self.edit_inst_name = inst.name.clone();
            self.edit_inst_mc_version = inst.mc_version.clone();
            self.edit_inst_loader = inst.loader;
            self.edit_inst_loader_version = inst.loader_version.clone().unwrap_or_default();
            self.edit_inst_java_path = inst
                .java_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            self.edit_inst_width = inst.window_width.map(|v| v.to_string()).unwrap_or_default();
            self.edit_inst_height = inst
                .window_height
                .map(|v| v.to_string())
                .unwrap_or_default();
            self.edit_inst_fullscreen = inst.fullscreen;
            self.edit_inst_min_ram = inst.min_ram_mb.unwrap_or(self.config.default_min_ram_mb);
            self.edit_inst_max_ram = inst.max_ram_mb.unwrap_or(self.config.default_max_ram_mb);
            self.edit_inst_jvm_args = inst
                .jvm_args
                .clone()
                .unwrap_or_else(|| self.config.default_jvm_args.clone());
            if let Some(kind) = self.instance_sub_tab.content_kind() {
                self.installed_files = mgr.list_content(&inst, kind).unwrap_or_default();
            } else {
                self.installed_files.clear();
            }
            self.instance_worlds = mgr.list_world_details(&inst).unwrap_or_default();
            self.instance_backups = mgr.list_backups(&inst).unwrap_or_default();
        } else {
            self.installed_files.clear();
            self.instance_worlds.clear();
            self.instance_backups.clear();
        }
    }

    fn current_search_query(&self) -> SearchQuery {
        let (mc_ver, loader) = if self.modrinth_filter_instance {
            if let Some(inst) = self.selected_instance() {
                (Some(inst.mc_version.clone()), Some(inst.loader))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        SearchQuery {
            query: self.modrinth_query.clone(),
            project_type: self.modrinth_type,
            mc_version: mc_ver,
            loader,
            category: if matches!(self.modrinth_type, ProjectType::Mod | ProjectType::Modpack) {
                self.modrinth_category.clone()
            } else {
                None
            },
            sort: self.modrinth_sort,
            limit: 24,
            offset: self.modrinth_offset,
        }
    }

    fn start_launch(&mut self, id: String, safe_mode: bool) -> Task<Message> {
        let lang = self.lang();
        let vi = self.i18n().is_vi();
        if self.busy_launch || self.running_game.is_some() {
            self.set_banner(
                StatusKind::Error,
                if vi {
                    "Đang có tiến trình game hoặc chuẩn bị khởi chạy."
                } else {
                    "Another game session or launch preparation is already active."
                },
            );
            return Task::none();
        }
        let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
            return Task::none();
        };
        let Some(account) = self.accounts.active_account().cloned() else {
            self.active_tab = NavTab::Accounts;
            self.set_banner(
                StatusKind::Error,
                if vi {
                    "Chưa có tài khoản nào! Hãy thêm tài khoản Offline trước khi chơi."
                } else {
                    "No active account! Add an Offline account first to play."
                },
            );
            return Task::none();
        };

        self.busy_launch = true;
        self.crash_diagnosis = None;
        if self.config.auto_open_console_on_launch {
            self.active_tab = NavTab::Console;
        }
        self.set_banner(
            StatusKind::Info,
            if safe_mode {
                if vi {
                    format!(
                        "Đang khởi chạy Chế độ An Toàn '{}' (MC {} • {})...",
                        inst.name, inst.mc_version, inst.loader
                    )
                } else {
                    format!(
                        "Launching '{}' in Safe Mode (MC {} • {})...",
                        inst.name, inst.mc_version, inst.loader
                    )
                }
            } else if vi {
                format!(
                    "Đang chuẩn bị khởi chạy '{}' (MC {} • {})...",
                    inst.name, inst.mc_version, inst.loader
                )
            } else {
                format!(
                    "Preparing to launch '{}' (MC {} • {})...",
                    inst.name, inst.mc_version, inst.loader
                )
            },
        );

        let http = self.ctx.http.clone();
        let paths = self.ctx.paths.clone();
        let mut config = self.config.clone();
        let total_ram_mb = self.hardware.total_ram_mb;
        let scripts = self.script_store.scripts.clone();
        let progress_tx = self.progress_tx.clone();
        let log_tx = self.log_tx.clone();
        let exit_tx = self.game_exit_tx.clone();
        let (kill_tx, kill_rx) = tokio::sync::oneshot::channel::<()>();

        self.running_game = Some(RunningHandle {
            instance_id: inst.id.clone(),
            instance_name: inst.name.clone(),
            started_at: Instant::now(),
            started_wall: std::time::SystemTime::now(),
            log_start_idx: self.logs.len(),
            kill_tx: Some(kill_tx),
        });

        Task::perform(
            async move {
                // 1. Refresh Microsoft account if expired
                let active_acc = if account.is_microsoft() && account.is_expired() {
                    let _ = log_tx.send(GameLogEntry::system(
                        "Refreshing expiring Microsoft token...",
                    ));
                    refresh_microsoft_account(&http, &config.microsoft_client_id, &account)
                        .await
                        .map_err(|e| e.to_string())?
                } else {
                    account
                };

                // 2. Execute Pre-Launch Rhai Automation Hooks (skipped in Safe Mode)
                if !safe_mode && config.run_automation_hooks {
                    let results = run_hook(
                        paths.clone(),
                        http.clone(),
                        &scripts,
                        ScriptHook::PreLaunch,
                        &inst,
                    )
                    .await;
                    for r in results {
                        for line in &r.logs {
                            let _ = log_tx.send(GameLogEntry::system(format!(
                                "[Pre-Launch: {}] {line}",
                                r.script_name
                            )));
                        }
                        if let Some(err) = r.error {
                            let _ = log_tx.send(GameLogEntry::classify(
                                "Automation",
                                format!("Hook '{}' error: {err}", r.script_name),
                                true,
                            ));
                        }
                    }
                }

                // Reload instance in case Pre-Launch script updated RAM/JVM/mods
                let mut fresh_inst = InstanceManager::new(&paths).get(&inst.id).unwrap_or(inst);

                if safe_mode {
                    let _ = log_tx.send(GameLogEntry::system(
                        "[Safe Mode] Launching without OxideEngine companion mod or custom JVM arguments.",
                    ));
                    fresh_inst.jvm_args = None;
                    config.default_jvm_args.clear();
                    config.auto_sync_companion_mod = false;
                }

                // 2b. Non-destructive preflight diagnostics (stale cleanup, RAM, duplicate IDs, missing deps)
                let preflight_dir = fresh_inst.game_dir(&paths);
                let preflight_loader = fresh_inst.loader;
                let min_ram = fresh_inst.min_ram_mb.unwrap_or(config.default_min_ram_mb);
                let max_ram = fresh_inst
                    .max_ram_mb
                    .unwrap_or(config.default_max_ram_mb)
                    .max(min_ram);
                if let Ok(rep) = tokio::task::spawn_blocking(move || {
                    run_launch_preflight(
                        &preflight_dir,
                        preflight_loader,
                        min_ram,
                        max_ram,
                        total_ram_mb,
                        lang,
                    )
                })
                .await
                {
                    if !rep.cleaned_stale_files.is_empty() {
                        let _ = log_tx.send(GameLogEntry::system(format!(
                            "[Preflight] Cleaned stale files: {}",
                            rep.cleaned_stale_files.join(", ")
                        )));
                    }
                    if !rep.repaired_configs.is_empty() {
                        let _ = log_tx.send(GameLogEntry::system(format!(
                            "[Preflight] Auto-repaired malformed mod configs: {}",
                            rep.repaired_configs.join(", ")
                        )));
                    }
                    for warn in &rep.warnings {
                        let _ =
                            log_tx.send(GameLogEntry::system(format!("[Preflight] WARN: {warn}")));
                    }
                    for dup in &rep.duplicate_mod_ids {
                        let _ = log_tx.send(GameLogEntry::system(format!(
                            "[Preflight] DUPLICATE MOD ID: {dup}"
                        )));
                    }
                    for missing in &rep.missing_dependencies {
                        let _ = log_tx.send(GameLogEntry::system(format!(
                            "[Preflight] MISSING DEPENDENCY: {missing}"
                        )));
                    }
                }

                // 3. Prepare files, libraries, modern+legacy natives, assets, Java & LaunchSpec
                let mut spec = prepare_launch(
                    &http,
                    &paths,
                    &config,
                    &fresh_inst,
                    &active_acc,
                    Some(progress_tx),
                )
                .await
                .map_err(|e| e.to_string())?;

                // 3b. Apply OxideBoost Hardware-Aware FPS Runtime & Companion Mod sync
                let boost_active =
                    !safe_mode && (fresh_inst.oxide_boost || fresh_inst.loader == ModLoader::Oxide);
                if let Some(note) = sync_companion_mod_for_mc(
                    &spec.working_dir,
                    &fresh_inst.mc_version,
                    fresh_inst.loader,
                    spec.java_major,
                    boost_active && config.auto_sync_companion_mod,
                ) {
                    let _ = log_tx.send(GameLogEntry::system(format!("[OxideBoost] {note}")));
                }
                if boost_active {
                    let hw = HardwareProfile::detect();
                    let active_preset = BoostPreset::from_key(&config.boost_preset);
                    if let Ok(tweaked) =
                        apply_launch_safe_tweaks(&spec.working_dir, &hw, active_preset)
                        && !tweaked.is_empty()
                    {
                        let _ = log_tx.send(GameLogEntry::system(format!(
                            "[OxideBoost] Applied low-end launch tweaks ({})",
                            tweaked.join(", ")
                        )));
                    }
                    if fresh_inst.window_width.is_none()
                        && fresh_inst.window_height.is_none()
                        && !fresh_inst.fullscreen
                        && !spec.game_args.iter().any(|a| a == "--width")
                        && let Some((w, h)) = recommended_window_size(&hw, active_preset)
                    {
                        spec.game_args.push("--width".to_string());
                        spec.game_args.push(w.to_string());
                        spec.game_args.push("--height".to_string());
                        spec.game_args.push(h.to_string());
                        let _ = log_tx.send(GameLogEntry::system(
                            "[OxideBoost] Auto 720p window (1280x720) applied for Potato PC / low-end iGPU (override anytime in Edit Instance)"
                                .to_string(),
                        ));
                    }
                    let plan = build_runtime_plan_with_options(
                        &hw,
                        spec.java_major,
                        max_ram,
                        &spec.working_dir,
                        active_preset,
                        config.enable_aot_cache,
                    );
                    apply_plan_to_launch_spec(&mut spec, &plan);
                    for note in &plan.summary_notes {
                        let _ = log_tx.send(GameLogEntry::system(format!("[OxideBoost] {note}")));
                    }
                }

                let _ = log_tx.send(GameLogEntry::system(format!(
                    "[Launch] {}",
                    spec.prepare_summary
                )));
                let _ = log_tx.send(GameLogEntry::system(format!(
                    "Launching Java {}: {} | MainClass: {}",
                    spec.java_major,
                    spec.java_bin.display(),
                    spec.main_class
                )));

                // 4. Spawn Minecraft process
                let mut child = spawn_minecraft(&spec, fresh_inst.name.clone(), log_tx.clone())
                    .await
                    .map_err(|e| e.to_string())?;

                let inst_id = fresh_inst.id.clone();
                let inst_name = fresh_inst.name.clone();
                let ret_id = inst_id.clone();
                let ret_name = inst_name.clone();
                let started = Instant::now();

                // Watch process exit or kill signal in background
                tokio::spawn(async move {
                    let exit_code = tokio::select! {
                        status = child.wait() => {
                            status.ok().and_then(|s| s.code())
                        }
                        _ = kill_rx => {
                            let _ = child.kill().await;
                            let _ = log_tx.send(GameLogEntry::system(format!(
                                "Force-stopped game process '{}'.",
                                inst_name
                            )));
                            None
                        }
                    };
                    let elapsed = started.elapsed().as_secs();

                    // Execute Post-Exit Rhai Hooks
                    if !safe_mode && config.run_automation_hooks {
                        let results =
                            run_hook(paths, http, &scripts, ScriptHook::PostExit, &fresh_inst)
                                .await;
                        for r in results {
                            for line in &r.logs {
                                let _ = log_tx.send(GameLogEntry::system(format!(
                                    "[Post-Exit: {}] {line}",
                                    r.script_name
                                )));
                            }
                        }
                    }

                    let _ = exit_tx.send((inst_id, exit_code, elapsed));
                });

                Ok((ret_id, ret_name))
            },
            Message::GameLaunchReady,
        )
    }

    fn trigger_modrinth_search(&mut self) -> Task<Message> {
        let source = self.content_source;
        if source == ContentSource::CurseForge
            && cf_resolve_api_key(Some(&self.config.curseforge_api_key)).is_none()
        {
            self.modrinth_loading = false;
            self.modrinth_hits.clear();
            self.modrinth_total = 0;
            return Task::none();
        }
        self.modrinth_loading = true;
        let http = self.ctx.http.clone();
        let q = self.current_search_query();
        let cf_key = self.config.curseforge_api_key.clone();
        Task::perform(
            async move {
                let res = match source {
                    ContentSource::Modrinth => search_projects(&http, &q).await,
                    ContentSource::CurseForge => {
                        cf_search_projects(&http, Some(cf_key.as_str()), &q).await
                    }
                };
                res.map(|r| (r.hits, r.total_hits))
                    .map_err(|e| e.to_string())
            },
            Message::ModrinthSearchResult,
        )
    }

    fn trigger_loader_versions_fetch(&mut self) -> Task<Message> {
        if self.new_inst_loader == ModLoader::Vanilla {
            self.available_loader_versions.clear();
            self.new_inst_loader_version = None;
            return Task::none();
        }
        let http = self.ctx.http.clone();
        let loader = self.new_inst_loader;
        let mc_ver = self.new_inst_mc_version.clone();
        Task::perform(
            async move {
                fetch_loader_versions(&http, loader, &mc_ver)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::LoaderVersionsLoaded,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                if tab == NavTab::Modrinth
                    && self.modrinth_hits.is_empty()
                    && !self.modrinth_loading
                {
                    return self.trigger_modrinth_search();
                }
                Task::none()
            }
            Message::DismissBanner => {
                self.banner = None;
                Task::none()
            }
            Message::PollTick => {
                // Drain realtime logs
                let drained = {
                    let mut buf = Vec::new();
                    if let Ok(mut rx) = self.log_rx.lock() {
                        while let Ok(entry) = rx.try_recv() {
                            buf.push(entry);
                        }
                    }
                    buf
                };
                for e in drained {
                    self.push_log(e);
                }
                // Drain download progress (and drop stale events once no download task is running)
                let active = self.has_active_progress_task();
                if let Ok(mut rx) = self.progress_rx.lock() {
                    let mut latest = None;
                    while let Ok(p) = rx.try_recv() {
                        latest = Some(p);
                    }
                    if active {
                        if let Some(p) = latest {
                            self.active_progress = Some(p);
                        }
                    } else {
                        self.active_progress = None;
                    }
                }
                // Check game exit signal
                let exited = self
                    .game_exit_rx
                    .lock()
                    .ok()
                    .and_then(|mut rx| rx.try_recv().ok());
                if let Some((instance_id, code, elapsed_secs)) = exited {
                    return self.update(Message::GameExited {
                        instance_id,
                        code,
                        elapsed_secs,
                    });
                }
                Task::none()
            }

            // Manifest & Loaders
            Message::ManifestLoaded(res) => {
                match res {
                    Ok(m) => {
                        if self.new_inst_mc_version.is_empty() || self.manifest.is_none() {
                            self.new_inst_mc_version = m.latest.release.clone();
                        }
                        self.manifest = Some(m);
                        return self.trigger_loader_versions_fetch();
                    }
                    Err(e) => {
                        self.push_log(GameLogEntry::classify(
                            "Mojang",
                            format!("Failed to load Minecraft version manifest: {e}"),
                            true,
                        ));
                    }
                }
                Task::none()
            }
            Message::LoaderVersionsLoaded(res) => {
                match res {
                    Ok(versions) => {
                        self.new_inst_loader_version = versions.first().cloned();
                        self.available_loader_versions = versions;
                    }
                    Err(e) => {
                        self.available_loader_versions.clear();
                        self.new_inst_loader_version = None;
                        self.push_log(GameLogEntry::classify("Loader", e, true));
                    }
                }
                Task::none()
            }

            // Instances
            Message::SelectInstance(id) => {
                self.selected_instance_id = Some(id.clone());
                self.confirm_delete_instance = None;
                self.show_edit_instance = false;
                self.config.last_selected_instance = Some(id);
                let _ = self.config.save(&self.ctx.paths.config_file());
                self.sync_selected_instance_fields();
                Task::none()
            }
            Message::InstanceSearchChanged(q) => {
                self.instance_search = q;
                Task::none()
            }
            Message::ToggleCreateForm => {
                self.show_create_form = !self.show_create_form;
                if self.show_create_form && self.available_loader_versions.is_empty() {
                    return self.trigger_loader_versions_fetch();
                }
                Task::none()
            }
            Message::NewInstNameChanged(v) => {
                self.new_inst_name = v;
                Task::none()
            }
            Message::NewInstVersionSelected(v) => {
                self.new_inst_mc_version = v;
                self.trigger_loader_versions_fetch()
            }
            Message::NewInstLoaderSelected(loader) => {
                self.new_inst_loader = loader;
                self.trigger_loader_versions_fetch()
            }
            Message::NewInstLoaderVerSelected(v) => {
                self.new_inst_loader_version = Some(v);
                Task::none()
            }
            Message::ToggleShowSnapshots(v) => {
                self.show_snapshots = v;
                Task::none()
            }
            Message::CreateInstanceSubmit => {
                let name = if self.new_inst_name.trim().is_empty() {
                    format!(
                        "{} {}",
                        self.new_inst_loader.display_name(),
                        self.new_inst_mc_version
                    )
                } else {
                    self.new_inst_name.trim().to_string()
                };
                let inst = Instance::new(
                    name,
                    self.new_inst_mc_version.clone(),
                    self.new_inst_loader,
                    self.new_inst_loader_version.clone(),
                );
                let vi = self.i18n().is_vi();
                let mgr = InstanceManager::new(&self.ctx.paths);
                match mgr.create(&inst) {
                    Ok(()) => {
                        self.new_inst_name.clear();
                        self.show_create_form = false;
                        self.selected_instance_id = Some(inst.id.clone());
                        self.reload_instances();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Đã tạo instance '{}' (MC {} • {})",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            } else {
                                format!(
                                    "Created instance '{}' (MC {} • {})",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            },
                        );
                        if self.config.run_automation_hooks {
                            let paths = self.ctx.paths.clone();
                            let http = self.ctx.http.clone();
                            let scripts = self.script_store.scripts.clone();
                            let log_tx = self.log_tx.clone();
                            tokio::spawn(async move {
                                let results = run_hook(
                                    paths,
                                    http,
                                    &scripts,
                                    ScriptHook::OnInstanceCreate,
                                    &inst,
                                )
                                .await;
                                for r in results {
                                    let _ = log_tx.send(GameLogEntry::system(format!(
                                        "[Hook OnInstanceCreate] {}: {}",
                                        r.script_name,
                                        if r.success { "OK" } else { "ERROR" }
                                    )));
                                }
                            });
                        }
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Tạo instance lỗi: {e}")
                        } else {
                            format!("Failed to create instance: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::DuplicateInstance(id) => {
                let vi = self.i18n().is_vi();
                match InstanceManager::new(&self.ctx.paths).duplicate(&id, None) {
                    Ok(cloned) => {
                        self.selected_instance_id = Some(cloned.id.clone());
                        self.reload_instances();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đã nhân bản instance thành '{}'!", cloned.name)
                            } else {
                                format!("Duplicated instance as '{}'!", cloned.name)
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Nhân bản lỗi: {e}")
                        } else {
                            format!("Duplicate failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::RequestDeleteInstance(id) => {
                self.confirm_delete_instance = Some(id);
                Task::none()
            }
            Message::CancelDeleteInstance => {
                self.confirm_delete_instance = None;
                Task::none()
            }
            Message::DeleteInstance(id) => {
                let vi = self.i18n().is_vi();
                self.confirm_delete_instance = None;
                if self
                    .running_game
                    .as_ref()
                    .map(|r| r.instance_id == id)
                    .unwrap_or(false)
                {
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            "Không thể xóa instance đang chạy. Hãy dừng game trước."
                        } else {
                            "Cannot delete a running instance. Stop the game first."
                        },
                    );
                    return Task::none();
                }
                match InstanceManager::new(&self.ctx.paths).delete(&id) {
                    Ok(()) => {
                        self.show_edit_instance = false;
                        self.reload_instances();
                        self.set_banner(
                            StatusKind::Info,
                            if vi {
                                "Đã xóa instance."
                            } else {
                                "Instance deleted."
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Xóa lỗi: {e}")
                        } else {
                            format!("Delete failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ToggleEditInstance => {
                self.show_edit_instance = !self.show_edit_instance;
                if self.show_edit_instance {
                    self.sync_selected_instance_fields();
                }
                Task::none()
            }
            Message::ToggleJvmConfig => {
                self.show_jvm_config = !self.show_jvm_config;
                Task::none()
            }
            Message::EditInstNameChanged(v) => {
                self.edit_inst_name = v;
                Task::none()
            }
            Message::EditInstVersionSelected(v) => {
                self.edit_inst_mc_version = v;
                Task::none()
            }
            Message::EditInstLoaderSelected(l) => {
                self.edit_inst_loader = l;
                if l == ModLoader::Vanilla {
                    self.edit_inst_loader_version.clear();
                }
                Task::none()
            }
            Message::EditInstLoaderVerChanged(v) => {
                self.edit_inst_loader_version = v;
                Task::none()
            }
            Message::EditInstJavaPathChanged(v) => {
                self.edit_inst_java_path = v;
                Task::none()
            }
            Message::EditInstWidthChanged(v) => {
                self.edit_inst_width = v;
                Task::none()
            }
            Message::EditInstHeightChanged(v) => {
                self.edit_inst_height = v;
                Task::none()
            }
            Message::EditInstFullscreenToggled(v) => {
                self.edit_inst_fullscreen = v;
                Task::none()
            }
            Message::SaveInstanceProfile => {
                let vi = self.i18n().is_vi();
                if let Some(mut inst) = self.selected_instance().cloned() {
                    let trimmed_name = self.edit_inst_name.trim();
                    if !trimmed_name.is_empty() {
                        inst.name = trimmed_name.to_string();
                    }
                    if !self.edit_inst_mc_version.trim().is_empty() {
                        inst.mc_version = self.edit_inst_mc_version.trim().to_string();
                    }
                    inst.loader = self.edit_inst_loader;
                    let lv = self.edit_inst_loader_version.trim();
                    inst.loader_version = if inst.loader == ModLoader::Vanilla || lv.is_empty() {
                        None
                    } else {
                        Some(lv.to_string())
                    };
                    let jp = self.edit_inst_java_path.trim();
                    inst.java_path = if jp.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(jp))
                    };
                    inst.window_width = self.edit_inst_width.trim().parse::<u32>().ok();
                    inst.window_height = self.edit_inst_height.trim().parse::<u32>().ok();
                    inst.fullscreen = self.edit_inst_fullscreen;

                    invalidate_aot_cache(&inst.game_dir(&self.ctx.paths));
                    match InstanceManager::new(&self.ctx.paths).save(&inst) {
                        Ok(()) => {
                            self.show_edit_instance = false;
                            self.reload_instances();
                            self.set_banner(
                                StatusKind::Success,
                                if vi {
                                    format!("Đã cập nhật thông tin Instance '{}'.", inst.name)
                                } else {
                                    format!("Saved profile for '{}'.", inst.name)
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                }
                Task::none()
            }
            Message::RepairInstance(id) => {
                let vi = self.i18n().is_vi();
                if self.busy_repair || self.busy_launch {
                    return Task::none();
                }
                let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
                    return Task::none();
                };
                let account =
                    self.accounts.active_account().cloned().unwrap_or_else(|| {
                        Account::new_offline("Player").expect("valid offline name")
                    });
                self.busy_repair = true;
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "Đang kiểm tra SHA-1, thư viện và giải nén lại natives cho '{}'...",
                            inst.name
                        )
                    } else {
                        format!(
                            "Verifying SHA-1 checksums, libraries, and re-extracting natives for '{}'...",
                            inst.name
                        )
                    },
                );
                let http = self.ctx.http.clone();
                let paths = self.ctx.paths.clone();
                let config = self.config.clone();
                let progress_tx = self.progress_tx.clone();
                Task::perform(
                    async move {
                        invalidate_aot_cache(&inst.game_dir(&paths));
                        let spec = repair_instance_files(
                            &http,
                            &paths,
                            &config,
                            &inst,
                            &account,
                            Some(progress_tx),
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                        Ok(format!(
                            "{} (Java {}, MainClass: {})",
                            inst.name, spec.java_major, spec.main_class
                        ))
                    },
                    Message::RepairInstanceFinished,
                )
            }
            Message::RepairInstanceFinished(res) => {
                let vi = self.i18n().is_vi();
                self.busy_repair = false;
                self.clear_progress();
                match res {
                    Ok(summary) => self.set_banner(
                        StatusKind::Success,
                        if vi {
                            format!("Đã kiểm tra & sửa toàn bộ tệp game và natives thành công: {summary}")
                        } else {
                            format!("Verified & repaired game files and natives cleanly: {summary}")
                        },
                    ),
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Kiểm tra/sửa tệp thất bại: {e}")
                        } else {
                            format!("Verify / repair failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::OpenInstanceFolder(id) => {
                let dir = self.ctx.paths.instance_dir(&id);
                let _ = open::that(dir);
                Task::none()
            }
            Message::SelectInstanceSubTab(tab) => {
                self.instance_sub_tab = tab;
                self.sync_selected_instance_fields();
                Task::none()
            }
            Message::ModFilterChanged(q) => {
                self.mod_filter_query = q;
                Task::none()
            }
            Message::ToggleContentFile(filename) => {
                let vi = self.i18n().is_vi();
                if let Some(inst) = self.selected_instance().cloned()
                    && let Some(kind) = self.instance_sub_tab.content_kind()
                {
                    match InstanceManager::new(&self.ctx.paths)
                        .toggle_content(&inst, kind, &filename)
                    {
                        Ok(new_name) => {
                            self.sync_selected_instance_fields();
                            self.set_banner(
                                StatusKind::Info,
                                if vi {
                                    format!("Đã đổi trạng thái -> {new_name}")
                                } else {
                                    format!("Toggled -> {new_name}")
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                }
                Task::none()
            }
            Message::RemoveContentFile(filename) => {
                let vi = self.i18n().is_vi();
                if let Some(mut inst) = self.selected_instance().cloned()
                    && let Some(kind) = self.instance_sub_tab.content_kind()
                {
                    match InstanceManager::new(&self.ctx.paths)
                        .remove_content(&mut inst, kind, &filename)
                    {
                        Ok(()) => {
                            self.reload_instances();
                            self.set_banner(
                                StatusKind::Info,
                                if vi {
                                    format!("Đã gỡ {filename}")
                                } else {
                                    format!("Removed {filename}")
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                }
                Task::none()
            }
            Message::BackupSingleWorld(world_name) => {
                let Some(inst) = self.selected_instance().cloned() else {
                    return Task::none();
                };
                let paths = self.ctx.paths.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            InstanceManager::new(&paths)
                                .backup_worlds(&inst, Some(&world_name))
                                .map(|p| p.display().to_string())
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::BackupFinished,
                )
            }
            Message::DeleteWorld(world_name) => {
                let vi = self.i18n().is_vi();
                if let Some(inst) = self.selected_instance().cloned() {
                    match InstanceManager::new(&self.ctx.paths).delete_world(&inst, &world_name) {
                        Ok(()) => {
                            self.sync_selected_instance_fields();
                            self.set_banner(
                                StatusKind::Info,
                                if vi {
                                    format!("Đã xóa thế giới '{world_name}'.")
                                } else {
                                    format!("Deleted world '{world_name}'.")
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                }
                Task::none()
            }
            Message::RestoreWorldBackup(zip_path) => {
                let Some(inst) = self.selected_instance().cloned() else {
                    return Task::none();
                };
                let paths = self.ctx.paths.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            InstanceManager::new(&paths)
                                .restore_backup(&inst, &zip_path)
                                .map(|p| p.display().to_string())
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::RestoreBackupFinished,
                )
            }
            Message::RestoreBackupFinished(res) => {
                let vi = self.i18n().is_vi();
                match res {
                    Ok(path) => {
                        self.sync_selected_instance_fields();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đã khôi phục bản sao lưu thế giới vào: {path}")
                            } else {
                                format!("Restored world backup into: {path}")
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Khôi phục lỗi: {e}")
                        } else {
                            format!("Restore failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::InstanceRamMinChanged(v) => {
                self.edit_inst_min_ram = v;
                if self.edit_inst_max_ram < v {
                    self.edit_inst_max_ram = v;
                }
                Task::none()
            }
            Message::InstanceRamMaxChanged(v) => {
                self.edit_inst_max_ram = v.max(self.edit_inst_min_ram);
                Task::none()
            }
            Message::InstanceJvmArgsChanged(v) => {
                self.edit_inst_jvm_args = v;
                Task::none()
            }
            Message::SaveInstanceSettings => {
                let vi = self.i18n().is_vi();
                if let Some(mut inst) = self.selected_instance().cloned() {
                    inst.min_ram_mb = Some(self.edit_inst_min_ram);
                    inst.max_ram_mb = Some(self.edit_inst_max_ram);
                    inst.jvm_args = Some(self.edit_inst_jvm_args.clone());
                    match InstanceManager::new(&self.ctx.paths).save(&inst) {
                        Ok(()) => {
                            self.reload_instances();
                            self.set_banner(
                                StatusKind::Success,
                                if vi {
                                    format!("Đã lưu cấu hình RAM/JVM cho '{}'", inst.name)
                                } else {
                                    format!("Saved RAM/JVM settings for '{}'", inst.name)
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                }
                Task::none()
            }
            Message::BackupInstanceWorlds(id) => {
                let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
                    return Task::none();
                };
                let paths = self.ctx.paths.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            InstanceManager::new(&paths)
                                .backup_worlds(&inst, None)
                                .map(|p| p.display().to_string())
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::BackupFinished,
                )
            }
            Message::BackupFinished(res) => {
                let vi = self.i18n().is_vi();
                match res {
                    Ok(path) => {
                        self.sync_selected_instance_fields();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đã sao lưu thế giới thành công: {path}")
                            } else {
                                format!("World backup saved: {path}")
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Sao lưu thất bại: {e}")
                        } else {
                            format!("Backup failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::UpdateInstanceMods(id) => {
                let vi = self.i18n().is_vi();
                if self.updating_mods {
                    return Task::none();
                }
                let Some(mut inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
                    return Task::none();
                };
                self.updating_mods = true;
                let http = self.ctx.http.clone();
                let paths = self.ctx.paths.clone();
                let progress_tx = self.progress_tx.clone();
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!("Đang kiểm tra cập nhật mod cho '{}'...", inst.name)
                    } else {
                        format!("Checking for mod updates in '{}'...", inst.name)
                    },
                );
                Task::perform(
                    async move {
                        update_all_content(&http, &paths, &mut inst, Some(progress_tx))
                            .await
                            .map(|rep| (inst, rep))
                            .map_err(|e| e.to_string())
                    },
                    Message::ModsUpdated,
                )
            }
            Message::ModsUpdated(res) => {
                let vi = self.i18n().is_vi();
                self.updating_mods = false;
                self.clear_progress();
                match res {
                    Ok((_inst, rep)) => {
                        self.reload_instances();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Cập nhật xong: {} mod mới, {} đã mới nhất, {} lỗi.",
                                    rep.updated.len(),
                                    rep.up_to_date,
                                    rep.failed.len()
                                )
                            } else {
                                format!(
                                    "Update complete: {} updated, {} up to date, {} failed.",
                                    rep.updated.len(),
                                    rep.up_to_date,
                                    rep.failed.len()
                                )
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Cập nhật mod lỗi: {e}")
                        } else {
                            format!("Mod update failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ToggleInstanceOxideBoost(enabled) => {
                if let Some(mut inst) = self.selected_instance().cloned() {
                    inst.oxide_boost = enabled;
                    let _ = InstanceManager::new(&self.ctx.paths).save(&inst);
                    self.reload_instances();
                }
                Task::none()
            }
            Message::ApplyLowEndPreset(id) => {
                // 1-click low-end optimization: PotatoPc preset + 1280x720 window + MC 26.3 Fast configs & FPS mods
                self.config.boost_preset = BoostPreset::PotatoPc.key().to_string();
                let _ = self.config.save(&self.ctx.paths.config_file());
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) {
                    inst.window_width = Some(1280);
                    inst.window_height = Some(720);
                    inst.fullscreen = false;
                    inst.oxide_boost = true;
                    let _ = InstanceManager::new(&self.ctx.paths).save(inst);
                }
                self.edit_inst_width = "1280".to_string();
                self.edit_inst_height = "720".to_string();
                self.edit_inst_fullscreen = false;
                self.dismissed_hardware_tip = true;
                self.update(Message::ApplyOxideBoostStack(id))
            }
            Message::DismissHardwareTip => {
                self.dismissed_hardware_tip = true;
                Task::none()
            }
            Message::ApplyResolutionPreset(w, h) => {
                self.edit_inst_width = w.map(|v| v.to_string()).unwrap_or_default();
                self.edit_inst_height = h.map(|v| v.to_string()).unwrap_or_default();
                self.edit_inst_fullscreen = false;
                Task::none()
            }
            Message::ApplyRamPreset(min_mb, max_mb) => {
                self.edit_inst_min_ram = min_mb;
                self.edit_inst_max_ram = max_mb;
                Task::none()
            }
            Message::ApplyOxideBoostStack(id) => {
                let vi = self.i18n().is_vi();
                if self.boosting_fps {
                    return Task::none();
                }
                let Some(mut inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
                    return Task::none();
                };
                self.boosting_fps = true;
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "OxideBoost đang cài bộ Ultra-FPS (Sodium/Lithium/ImmediatelyFast/FerriteCore/MoreCulling/BadOptimizations/DynamicFPS/Krypton) & tối ưu config cho '{}'...",
                            inst.name
                        )
                    } else {
                        format!(
                            "OxideBoost installing Ultra-FPS stack (Sodium/Lithium/ImmediatelyFast/FerriteCore/MoreCulling/BadOptimizations/DynamicFPS/Krypton) & tuning configs for '{}'...",
                            inst.name
                        )
                    },
                );
                let http = self.ctx.http.clone();
                let paths = self.ctx.paths.clone();
                let hw = self.hardware.clone();
                let preset = self.active_boost_preset();
                let progress_tx = self.progress_tx.clone();
                Task::perform(
                    async move {
                        install_oxide_fps_stack(
                            &http,
                            &paths,
                            &mut inst,
                            &hw,
                            preset,
                            Some(progress_tx),
                        )
                        .await
                        .map(|rep| (inst, rep))
                        .map_err(|e| e.to_string())
                    },
                    Message::OxideBoostStackFinished,
                )
            }
            Message::OxideBoostStackFinished(res) => {
                let vi = self.i18n().is_vi();
                self.boosting_fps = false;
                self.clear_progress();
                match res {
                    Ok((inst, rep)) => {
                        self.reload_instances();
                        let rust_swap = if rep.replaced_by_rust.is_empty() {
                            String::new()
                        } else if vi {
                            format!(
                                " · Đã tắt {} mod Java trùng ({}) để nhân Rust OxideEngine chạy trực tiếp.",
                                rep.replaced_by_rust.len(),
                                rep.replaced_by_rust.join(", ")
                            )
                        } else {
                            format!(
                                " · Disabled {} superseded Java mod(s) ({}) so OxideEngine Rust takes over directly.",
                                rep.replaced_by_rust.len(),
                                rep.replaced_by_rust.join(", ")
                            )
                        };
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "OxideBoost hoàn tất cho '{}': đã cài {} mod, ghi {} config phần cứng ({} mod chưa có bản MC {}).{rust_swap}",
                                    inst.name,
                                    rep.installed.len(),
                                    rep.configs_written.len(),
                                    rep.skipped_incompatible.len(),
                                    inst.mc_version
                                )
                            } else {
                                format!(
                                    "OxideBoost finished for '{}': installed {} mods, wrote {} hardware configs ({} not yet available for MC {}).{rust_swap}",
                                    inst.name,
                                    rep.installed.len(),
                                    rep.configs_written.len(),
                                    rep.skipped_incompatible.len(),
                                    inst.mc_version
                                )
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("OxideBoost lỗi: {e}")
                        } else {
                            format!("OxideBoost failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ImportMrpackPathChanged(v) => {
                self.mrpack_import_path = v;
                Task::none()
            }
            Message::ImportLocalMrpackSubmit => {
                let raw = self.mrpack_import_path.trim().to_string();
                if raw.is_empty() {
                    return Task::none();
                }
                self.mrpack_import_path.clear();
                self.start_local_mrpack_import(PathBuf::from(raw))
            }
            Message::FileDropped(path) => {
                let vi = self.i18n().is_vi();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_default();
                if ext == "mrpack" {
                    return self.start_local_mrpack_import(path);
                }
                if ext == "zip"
                    && path.is_file()
                    && detect_modpack_archive_kind(&path)
                        .is_ok_and(|k| k == ModpackArchiveKind::CurseForgeZip)
                {
                    return self.start_local_mrpack_import(path);
                }
                if (ext == "jar" || ext == "zip") && path.is_file() {
                    let Some(inst) = self.selected_instance().cloned() else {
                        self.set_banner(
                            StatusKind::Error,
                            if vi {
                                "Hãy chọn một Instance trước khi kéo-thả tệp .jar hoặc .zip."
                            } else {
                                "Select an Instance first before dropping .jar or .zip files."
                            },
                        );
                        return Task::none();
                    };
                    let kind = if ext == "jar" {
                        ContentKind::Mod
                    } else if self.instance_sub_tab == InstanceSubTab::Shaders {
                        ContentKind::Shader
                    } else {
                        ContentKind::ResourcePack
                    };
                    let target_dir = inst.content_dir(&self.ctx.paths, kind);
                    let fname = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("dropped-file")
                        .to_string();
                    let _ = std::fs::create_dir_all(&target_dir);
                    match std::fs::copy(&path, target_dir.join(&fname)) {
                        Ok(_) => {
                            self.sync_selected_instance_fields();
                            self.set_banner(
                                StatusKind::Success,
                                if vi {
                                    format!(
                                        "Đã thêm '{}' vào {}/ của '{}'.",
                                        fname,
                                        kind.folder_name(),
                                        inst.name
                                    )
                                } else {
                                    format!(
                                        "Added '{}' into {}/ of '{}'.",
                                        fname,
                                        kind.folder_name(),
                                        inst.name
                                    )
                                },
                            );
                        }
                        Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                    }
                    return Task::none();
                }
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "Hỗ trợ kéo-thả .mrpack (Modpack), .jar (Mod), và .zip (Shader/Resource Pack). Đã nhận: {}",
                            path.display()
                        )
                    } else {
                        format!(
                            "Drag & drop supports .mrpack (Modpacks), .jar (Mods), and .zip (Shaders/Resource Packs). Got: {}",
                            path.display()
                        )
                    },
                );
                Task::none()
            }
            Message::ExportInstanceMrpack(id) => {
                let Some(inst) = self.instances.iter().find(|i| i.id == id).cloned() else {
                    return Task::none();
                };
                let paths = self.ctx.paths.clone();
                let dest = paths.backups_dir().join(format!(
                    "{}.mrpack",
                    oxidemc_core::instance::sanitize_id(&inst.name)
                ));
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            export_instance_to_mrpack(&paths, &inst, &dest)
                                .map(|p| p.display().to_string())
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::ExportMrpackFinished,
                )
            }
            Message::ExportMrpackFinished(res) => {
                let vi = self.i18n().is_vi();
                match res {
                    Ok(path) => self.set_banner(
                        StatusKind::Success,
                        if vi {
                            format!("Đã xuất Instance thành Modpack `.mrpack` tại: {path}")
                        } else {
                            format!("Exported Instance to `.mrpack`: {path}")
                        },
                    ),
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Xuất .mrpack lỗi: {e}")
                        } else {
                            format!("Export .mrpack failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ImageLoaded { key, bytes } => {
                self.pending_images.remove(&key);
                if let Some(data) = bytes {
                    self.image_cache
                        .insert(key, image::Handle::from_bytes(data));
                }
                Task::none()
            }
            Message::BoostPresetSelected(preset) => {
                let vi = self.i18n().is_vi();
                let lang = self.lang();
                self.config.boost_preset = preset.key().to_string();
                let _ = self.config.save(&self.ctx.paths.config_file());
                if preset == BoostPreset::PotatoPc
                    && let Some(inst) = self.selected_instance().cloned()
                {
                    let _ = apply_launch_safe_tweaks(
                        &inst.game_dir(&self.ctx.paths),
                        &self.hardware,
                        preset,
                    );
                }
                self.set_banner(
                    StatusKind::Success,
                    if vi {
                        format!("Đã chọn chế độ OxideBoost: {}", preset.label(lang))
                    } else {
                        format!("OxideBoost preset selected: {}", preset.label(lang))
                    },
                );
                Task::none()
            }
            Message::JumpToModrinthForInstance => {
                self.modrinth_filter_instance = true;
                self.active_tab = NavTab::Modrinth;
                self.trigger_modrinth_search()
            }

            // Launch Minecraft + Pre-Launch / Post-Exit Rhai Hooks
            Message::LaunchInstance(id) => self.start_launch(id, false),
            Message::LaunchInstanceSafeMode(id) => self.start_launch(id, true),
            Message::GameLaunchReady(res) => {
                let vi = self.i18n().is_vi();
                self.busy_launch = false;
                self.clear_progress();
                match res {
                    Ok((id, name)) => {
                        if let Ok(mut inst) = InstanceManager::new(&self.ctx.paths).get(&id) {
                            inst.last_played = Some(Utc::now());
                            let _ = InstanceManager::new(&self.ctx.paths).save(&inst);
                        }
                        self.reload_instances();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Minecraft '{name}' đã khởi chạy! Xem log chi tiết ở tab Console."
                                )
                            } else {
                                format!(
                                    "Minecraft '{name}' launched! View live output in the Console tab."
                                )
                            },
                        );
                    }
                    Err(err) => {
                        self.running_game = None;
                        self.set_banner(
                            StatusKind::Error,
                            if vi {
                                format!("Khởi chạy thất bại: {err}")
                            } else {
                                format!("Launch failed: {err}")
                            },
                        );
                    }
                }
                Task::none()
            }
            Message::StopRunningGame => {
                if let Some(handle) = &mut self.running_game
                    && let Some(tx) = handle.kill_tx.take()
                {
                    let _ = tx.send(());
                }
                Task::none()
            }
            Message::GameExited {
                instance_id,
                code,
                elapsed_secs,
            } => {
                let lang = self.lang();
                let vi = self.i18n().is_vi();
                let (started_wall, log_start_idx) = self
                    .running_game
                    .take()
                    .map(|h| (Some(h.started_wall), h.log_start_idx))
                    .unwrap_or((None, 0));
                self.clear_progress();
                // Drain any final stderr/stdout lines emitted right before process exit
                let final_logs = {
                    let mut buf = Vec::new();
                    if let Ok(mut rx) = self.log_rx.lock() {
                        while let Ok(entry) = rx.try_recv() {
                            buf.push(entry);
                        }
                    }
                    buf
                };
                for e in final_logs {
                    self.push_log(e);
                }
                let inst_dir = self.ctx.paths.instance_dir(&instance_id);
                if let Ok(mut inst) = InstanceManager::new(&self.ctx.paths).get(&instance_id) {
                    inst.total_playtime_secs += elapsed_secs;
                    let _ = InstanceManager::new(&self.ctx.paths).save(&inst);
                }
                self.reload_instances();
                let code_str = code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "stopped".to_string());
                if code.is_some_and(|c| c != 0) {
                    if elapsed_secs < 15 {
                        invalidate_aot_cache(&inst_dir);
                    }
                    let slice_start = log_start_idx.min(self.logs.len());
                    let session_logs = &self.logs[slice_start..];
                    self.crash_diagnosis =
                        analyze_logs_localized(session_logs, lang).or_else(|| {
                            latest_crash_report_since(&inst_dir, started_wall)
                                .and_then(|p| analyze_crash_report_file(&p, lang))
                        });
                    if let Some(diag) = &self.crash_diagnosis {
                        self.set_banner(
                            StatusKind::Error,
                            if vi {
                                format!(
                                    "Game thoát lỗi (mã {code_str}) — Chẩn đoán: {} ({})",
                                    diag.title, diag.suggestion
                                )
                            } else {
                                format!(
                                    "Game exited with error (code {code_str}) — Diagnosis: {} ({})",
                                    diag.title, diag.suggestion
                                )
                            },
                        );
                    } else {
                        self.set_banner(
                            StatusKind::Error,
                            if vi {
                                format!(
                                    "Game thoát bất thường (mã: {code_str}). Xem tab Console để kiểm tra."
                                )
                            } else {
                                format!(
                                    "Game exited unexpectedly (code: {code_str}). Check the Console tab for details."
                                )
                            },
                        );
                    }
                } else {
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            format!(
                                "Game đã thoát (mã: {code_str}, thời gian chơi: {elapsed_secs} giây)."
                            )
                        } else {
                            format!(
                                "Game exited cleanly (code: {code_str}, session: {elapsed_secs}s)."
                            )
                        },
                    );
                }
                Task::none()
            }

            // Modrinth Browser
            Message::ModrinthTypeChanged(t) => {
                self.modrinth_type = t;
                self.modrinth_offset = 0;
                self.inspecting_project = None;
                self.inspecting_versions.clear();
                self.trigger_modrinth_search()
            }
            Message::ModrinthQueryChanged(q) => {
                self.modrinth_query = q;
                Task::none()
            }
            Message::ModrinthSortChanged(s) => {
                self.modrinth_sort = s;
                self.modrinth_offset = 0;
                self.trigger_modrinth_search()
            }
            Message::ContentSourceChanged(src) => {
                if self.content_source != src {
                    self.content_source = src;
                    self.modrinth_offset = 0;
                    self.inspecting_project = None;
                    self.inspecting_versions.clear();
                    self.modrinth_hits.clear();
                    self.modrinth_total = 0;
                    return self.trigger_modrinth_search();
                }
                Task::none()
            }
            Message::CurseForgeApiKeyChanged(v) => {
                self.config.curseforge_api_key = v;
                Task::none()
            }
            Message::ModrinthCategoryChanged(cat) => {
                self.modrinth_category = cat;
                self.modrinth_offset = 0;
                self.trigger_modrinth_search()
            }
            Message::ModrinthFilterByInstanceToggled(v) => {
                self.modrinth_filter_instance = v;
                self.modrinth_offset = 0;
                self.trigger_modrinth_search()
            }
            Message::ModrinthSearchSubmit => {
                if self.content_source == ContentSource::CurseForge
                    && !self.config.curseforge_api_key.trim().is_empty()
                {
                    let _ = self.config.save(&self.ctx.paths.config_file());
                }
                self.modrinth_offset = 0;
                self.trigger_modrinth_search()
            }
            Message::ModrinthPrevPage => {
                self.modrinth_offset = self.modrinth_offset.saturating_sub(24);
                self.trigger_modrinth_search()
            }
            Message::ModrinthNextPage => {
                if self.modrinth_offset + 24 < self.modrinth_total {
                    self.modrinth_offset += 24;
                    return self.trigger_modrinth_search();
                }
                Task::none()
            }
            Message::ModrinthSearchResult(res) => {
                let vi = self.i18n().is_vi();
                self.modrinth_loading = false;
                match res {
                    Ok((hits, total)) => {
                        let icon_jobs: Vec<(String, String)> = hits
                            .iter()
                            .filter_map(|h| {
                                h.icon_url
                                    .as_deref()
                                    .filter(|u| !u.is_empty())
                                    .map(|u| (format!("mod_{}", h.project_id), u.to_string()))
                            })
                            .collect();
                        self.modrinth_hits = hits;
                        self.modrinth_total = total;
                        let tasks: Vec<Task<Message>> = icon_jobs
                            .into_iter()
                            .map(|(k, u)| self.enqueue_image_fetch(k, u))
                            .collect();
                        return Task::batch(tasks);
                    }
                    Err(e) => {
                        self.set_banner(
                            StatusKind::Error,
                            if vi {
                                format!("Tìm Modrinth lỗi: {e}")
                            } else {
                                format!("Modrinth search failed: {e}")
                            },
                        );
                    }
                }
                Task::none()
            }
            Message::InspectModrinthVersions(hit) => {
                let project_id = hit.project_id.clone();
                self.inspecting_project = Some(hit);
                self.inspecting_versions.clear();
                self.loading_versions = true;
                let http = self.ctx.http.clone();
                let (mc_ver, loader) = if self.modrinth_filter_instance {
                    if let Some(inst) = self.selected_instance() {
                        (
                            Some(inst.mc_version.clone()),
                            if self.modrinth_type == ProjectType::Mod {
                                Some(inst.loader)
                            } else {
                                None
                            },
                        )
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                };
                Task::perform(
                    async move {
                        get_project_versions(&http, &project_id, mc_ver.as_deref(), loader)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ModrinthVersionsLoaded,
                )
            }
            Message::ModrinthVersionsLoaded(res) => {
                self.loading_versions = false;
                match res {
                    Ok(vers) => self.inspecting_versions = vers,
                    Err(e) => self.set_banner(StatusKind::Error, e),
                }
                Task::none()
            }
            Message::CloseVersionInspector => {
                self.inspecting_project = None;
                self.inspecting_versions.clear();
                self.loading_versions = false;
                Task::none()
            }
            Message::InstallSpecificModrinthVersion {
                project_id,
                title,
                version_id,
            } => {
                let vi = self.i18n().is_vi();
                if self.installing_projects.contains(&project_id) {
                    return Task::none();
                }
                let Some(mut inst) = self.selected_instance().cloned() else {
                    self.active_tab = NavTab::Instances;
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            "Hãy tạo hoặc chọn một Instance trước khi cài Mod/Shader/Resource Pack."
                        } else {
                            "Create or select an Instance before installing content."
                        },
                    );
                    return Task::none();
                };
                let kind = self
                    .modrinth_type
                    .content_kind()
                    .unwrap_or(ContentKind::Mod);
                self.installing_projects.insert(project_id.clone());
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "Đang cài phiên bản đã chọn của '{title}' vào '{}'...",
                            inst.name
                        )
                    } else {
                        format!(
                            "Installing selected version of '{title}' into '{}'...",
                            inst.name
                        )
                    },
                );
                let http = self.ctx.http.clone();
                let paths = self.ctx.paths.clone();
                let progress_tx = self.progress_tx.clone();
                Task::perform(
                    async move {
                        let res = install_project_with_deps(
                            &http,
                            &paths,
                            &mut inst,
                            &project_id,
                            Some(&version_id),
                            kind,
                            Some(progress_tx),
                        )
                        .await
                        .map(|rep| (inst, rep))
                        .map_err(|e| e.to_string());
                        Message::ModrinthInstallFinished {
                            project_id,
                            result: res,
                        }
                    },
                    |m| m,
                )
            }
            Message::ModrinthInstallHit(hit) => {
                let vi = self.i18n().is_vi();
                if self.installing_projects.contains(&hit.project_id) {
                    return Task::none();
                }
                let http = self.ctx.http.clone();
                let paths = self.ctx.paths.clone();
                let progress_tx = self.progress_tx.clone();
                let project_id = hit.project_id.clone();

                if self.modrinth_type == ProjectType::Modpack {
                    self.installing_projects.insert(project_id.clone());
                    let concurrency = self.config.download_concurrency;
                    let title = hit.title.clone();
                    let source = self.content_source;
                    let cf_key = self.config.curseforge_api_key.clone();
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            format!("Đang tải và tạo Instance từ Modpack '{title}'...")
                        } else {
                            format!("Downloading & creating Instance from Modpack '{title}'...")
                        },
                    );
                    return match source {
                        ContentSource::Modrinth => Task::perform(
                            async move {
                                let res = install_mrpack_from_project(
                                    &http,
                                    &paths,
                                    &project_id,
                                    Some(title),
                                    concurrency,
                                    Some(progress_tx),
                                )
                                .await
                                .map_err(|e| e.to_string());
                                Message::ModrinthModpackFinished {
                                    project_id,
                                    result: res,
                                }
                            },
                            |m| m,
                        ),
                        ContentSource::CurseForge => Task::perform(
                            async move {
                                let res = match project_id.parse::<u64>() {
                                    Ok(mod_id) => cf_install_modpack_from_project(
                                        &http,
                                        Some(cf_key.as_str()),
                                        &paths,
                                        mod_id,
                                        Some(title),
                                        concurrency,
                                        Some(progress_tx),
                                    )
                                    .await
                                    .map_err(|e| e.to_string()),
                                    Err(e) => Err(format!("Invalid CurseForge project ID: {e}")),
                                };
                                Message::CurseForgeModpackFinished {
                                    project_id,
                                    result: res,
                                }
                            },
                            |m| m,
                        ),
                    };
                }

                let Some(mut inst) = self.selected_instance().cloned() else {
                    self.active_tab = NavTab::Instances;
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            "Hãy tạo hoặc chọn một Instance trước khi cài Mod/Shader/Resource Pack."
                        } else {
                            "Create or select an Instance before installing Mods, Shaders, or Resource Packs."
                        },
                    );
                    return Task::none();
                };

                let kind = self
                    .modrinth_type
                    .content_kind()
                    .unwrap_or(ContentKind::Mod);
                let source = self.content_source;
                let cf_key = self.config.curseforge_api_key.clone();
                self.installing_projects.insert(project_id.clone());
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "Đang cài '{}' (+ thư viện phụ thuộc) vào '{}'...",
                            hit.title, inst.name
                        )
                    } else {
                        format!(
                            "Installing '{}' (+ dependencies) into '{}'...",
                            hit.title, inst.name
                        )
                    },
                );

                Task::perform(
                    async move {
                        let res = match source {
                            ContentSource::Modrinth => install_project_with_deps(
                                &http,
                                &paths,
                                &mut inst,
                                &project_id,
                                None,
                                kind,
                                Some(progress_tx),
                            )
                            .await
                            .map(|rep| (inst, rep))
                            .map_err(|e| e.to_string()),
                            ContentSource::CurseForge => match project_id.parse::<u64>() {
                                Ok(mod_id) => cf_install_mod_with_deps(
                                    &http,
                                    Some(cf_key.as_str()),
                                    &paths,
                                    &mut inst,
                                    mod_id,
                                    kind,
                                    Some(progress_tx),
                                )
                                .await
                                .map(|rep| (inst, rep))
                                .map_err(|e| e.to_string()),
                                Err(e) => Err(format!("Invalid CurseForge project ID: {e}")),
                            },
                        };
                        Message::ModrinthInstallFinished {
                            project_id,
                            result: res,
                        }
                    },
                    |m| m,
                )
            }
            Message::ModrinthInstallFinished { project_id, result } => {
                let vi = self.i18n().is_vi();
                self.installing_projects.remove(&project_id);
                if !self.has_active_progress_task() {
                    self.clear_progress();
                }
                match result {
                    Ok((inst, rep)) => {
                        self.reload_instances();
                        let summary = if rep.installed.is_empty() {
                            if vi {
                                format!("Đã cài sẵn trên '{}'.", inst.name)
                            } else {
                                format!("Already installed in '{}'.", inst.name)
                            }
                        } else if vi {
                            format!(
                                "Đã cài {} mục vào '{}': {}",
                                rep.installed.len(),
                                inst.name,
                                rep.installed.join(", ")
                            )
                        } else {
                            format!(
                                "Installed {} item(s) into '{}': {}",
                                rep.installed.len(),
                                inst.name,
                                rep.installed.join(", ")
                            )
                        };
                        self.set_banner(StatusKind::Success, summary);

                        if self.config.run_automation_hooks {
                            let paths = self.ctx.paths.clone();
                            let http = self.ctx.http.clone();
                            let scripts = self.script_store.scripts.clone();
                            let log_tx = self.log_tx.clone();
                            tokio::spawn(async move {
                                let results = run_hook(
                                    paths,
                                    http,
                                    &scripts,
                                    ScriptHook::OnModInstall,
                                    &inst,
                                )
                                .await;
                                for r in results {
                                    let _ = log_tx.send(GameLogEntry::system(format!(
                                        "[Hook OnModInstall] {}: {}",
                                        r.script_name,
                                        if r.success { "OK" } else { "ERROR" }
                                    )));
                                }
                            });
                        }
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Cài đặt thất bại: {e}")
                        } else {
                            format!("Install failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ModrinthModpackFinished { project_id, result } => {
                let vi = self.i18n().is_vi();
                self.installing_projects.remove(&project_id);
                if !self.has_active_progress_task() {
                    self.clear_progress();
                }
                match result {
                    Ok(inst) => {
                        self.selected_instance_id = Some(inst.id.clone());
                        self.reload_instances();
                        self.active_tab = NavTab::Instances;
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Đã cài xong Modpack '{}' (MC {} • {})! Bấm Khởi chạy để chơi ngay.",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            } else {
                                format!(
                                    "Installed Modpack '{}' (MC {} • {})! Click Launch to play.",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Cài Modpack thất bại: {e}")
                        } else {
                            format!("Modpack install failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::CurseForgeModpackFinished { project_id, result } => {
                let vi = self.i18n().is_vi();
                self.installing_projects.remove(&project_id);
                if !self.has_active_progress_task() {
                    self.clear_progress();
                }
                match result {
                    Ok(rep) => {
                        let inst = rep.instance;
                        self.selected_instance_id = Some(inst.id.clone());
                        self.reload_instances();
                        self.active_tab = NavTab::Instances;
                        let extra = if rep.skipped_no_api_key > 0 {
                            if vi {
                                format!(
                                    " — đã trích overrides, cần nhập CurseForge API Key ở Cài đặt để tự tải {} mod",
                                    rep.skipped_no_api_key
                                )
                            } else {
                                format!(
                                    " — overrides extracted; add a CurseForge API Key in Settings to auto-download {} mod(s)",
                                    rep.skipped_no_api_key
                                )
                            }
                        } else if !rep.blocked_mods.is_empty() {
                            if vi {
                                format!(
                                    " — đã tải {} mod, {} mod bị tác giả chặn tải ngoài (xem MANUAL_DOWNLOADS.txt)",
                                    rep.downloaded_mods,
                                    rep.blocked_mods.len()
                                )
                            } else {
                                format!(
                                    " — downloaded {} mod(s); {} blocked by author (see MANUAL_DOWNLOADS.txt)",
                                    rep.downloaded_mods,
                                    rep.blocked_mods.len()
                                )
                            }
                        } else if vi {
                            format!(" — đã tải {} mod", rep.downloaded_mods)
                        } else {
                            format!(" — downloaded {} mod(s)", rep.downloaded_mods)
                        };
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Đã nhập CurseForge Modpack '{}' (MC {} • {}){extra}",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            } else {
                                format!(
                                    "Imported CurseForge Modpack '{}' (MC {} • {}){extra}",
                                    inst.name, inst.mc_version, inst.loader
                                )
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Nhập CurseForge Modpack thất bại: {e}")
                        } else {
                            format!("CurseForge Modpack import failed: {e}")
                        },
                    ),
                }
                Task::none()
            }

            // Automation & Rhai Scripts
            Message::SelectScript(id) => {
                self.selected_script_id = Some(id.clone());
                if let Some(s) = self.script_store.scripts.iter().find(|s| s.id == id) {
                    self.script_editor_content = text_editor::Content::with_text(&s.code);
                }
                Task::none()
            }
            Message::NewScript => {
                let i18n = self.i18n();
                let s = AutomationScript::new(
                    i18n.t("New Script", "Kịch bản mới"),
                    i18n.t("Custom automation script", "Kịch bản tự động hóa tùy chỉnh"),
                    ScriptHook::Manual,
                    "// Rhai Script - Available API: mc.log, mc.backup_worlds, mc.install_mod, mc.update_mods, mc.set_ram, mc.write_option\nmc.log(\"Hello from \" + INSTANCE_NAME);\n",
                );
                let id = s.id.clone();
                self.script_editor_content = text_editor::Content::with_text(&s.code);
                self.script_store.upsert(s);
                self.selected_script_id = Some(id);
                let _ = self.script_store.save(&self.ctx.paths);
                Task::none()
            }
            Message::ImportTemplate(idx) => {
                let vi = self.i18n().is_vi();
                if let Some(tpl) = self.templates.get(idx).cloned() {
                    let mut copy = tpl;
                    copy.id = uuid::Uuid::new_v4().to_string();
                    copy.enabled = true;
                    let id = copy.id.clone();
                    self.script_editor_content = text_editor::Content::with_text(&copy.code);
                    self.script_store.upsert(copy.clone());
                    self.selected_script_id = Some(id);
                    let _ = self.script_store.save(&self.ctx.paths);
                    self.set_banner(
                        StatusKind::Success,
                        if vi {
                            format!("Đã thêm mẫu kịch bản '{}'", copy.name)
                        } else {
                            format!("Added template script '{}'", copy.name)
                        },
                    );
                }
                Task::none()
            }
            Message::ToggleScriptEnabled(id, enabled) => {
                if let Some(s) = self.script_store.scripts.iter_mut().find(|s| s.id == id) {
                    s.enabled = enabled;
                }
                let _ = self.script_store.save(&self.ctx.paths);
                Task::none()
            }
            Message::ScriptNameChanged(v) => {
                if let Some(s) = self.selected_script_mut() {
                    s.name = v;
                }
                Task::none()
            }
            Message::ScriptDescChanged(v) => {
                if let Some(s) = self.selected_script_mut() {
                    s.description = v;
                }
                Task::none()
            }
            Message::ScriptHookSelected(h) => {
                if let Some(s) = self.selected_script_mut() {
                    s.hook = h;
                }
                Task::none()
            }
            Message::ScriptTargetSelected(label) => {
                let target_id = if label == "All Instances" || label == "Tất cả Instance" {
                    None
                } else {
                    self.instances
                        .iter()
                        .find(|i| i.name == label)
                        .map(|i| i.id.clone())
                };
                if let Some(s) = self.selected_script_mut() {
                    s.target_instance_id = target_id;
                }
                Task::none()
            }
            Message::ScriptCodeAction(action) => {
                self.script_editor_content.perform(action);
                let text_now = self.script_editor_content.text();
                if let Some(s) = self.selected_script_mut() {
                    s.code = text_now;
                }
                Task::none()
            }
            Message::SaveCurrentScript => {
                let vi = self.i18n().is_vi();
                let text_now = self.script_editor_content.text();
                if let Some(s) = self.selected_script_mut() {
                    s.code = text_now;
                }
                match self.script_store.save(&self.ctx.paths) {
                    Ok(()) => self.set_banner(
                        StatusKind::Success,
                        if vi {
                            "Đã lưu kịch bản Rhai!"
                        } else {
                            "Rhai script saved!"
                        },
                    ),
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Lưu kịch bản lỗi: {e}")
                        } else {
                            format!("Failed to save script: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::DeleteCurrentScript => {
                let vi = self.i18n().is_vi();
                if let Some(id) = self.selected_script_id.take() {
                    self.script_store.remove(&id);
                    let _ = self.script_store.save(&self.ctx.paths);
                    self.selected_script_id =
                        self.script_store.scripts.first().map(|s| s.id.clone());
                    let next_code = self
                        .selected_script()
                        .map(|s| s.code.as_str())
                        .unwrap_or("");
                    self.script_editor_content = text_editor::Content::with_text(next_code);
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            "Đã xóa kịch bản."
                        } else {
                            "Script deleted."
                        },
                    );
                }
                Task::none()
            }
            Message::RunCurrentScript => {
                if self.script_running {
                    return Task::none();
                }
                let text_now = self.script_editor_content.text();
                if let Some(s) = self.selected_script_mut() {
                    s.code = text_now;
                }
                let _ = self.script_store.save(&self.ctx.paths);

                let Some(script) = self.selected_script().cloned() else {
                    return Task::none();
                };
                let target_inst = script
                    .target_instance_id
                    .as_deref()
                    .and_then(|tid| self.instances.iter().find(|i| i.id == tid).cloned())
                    .or_else(|| self.selected_instance().cloned());

                self.script_running = true;
                let paths = self.ctx.paths.clone();
                let http = self.ctx.http.clone();
                Task::perform(
                    async move { run_script(paths, http, script, target_inst).await },
                    Message::ScriptExecuted,
                )
            }
            Message::ScriptExecuted(res) => {
                let vi = self.i18n().is_vi();
                self.script_running = false;
                if res.instance_modified {
                    self.reload_instances();
                }
                for line in &res.logs {
                    self.push_log(GameLogEntry::system(format!(
                        "[Rhai: {}] {line}",
                        res.script_name
                    )));
                }
                if res.success {
                    self.set_banner(
                        StatusKind::Success,
                        if vi {
                            format!(
                                "Chạy '{}' thành công ({} ms).",
                                res.script_name, res.duration_ms
                            )
                        } else {
                            format!(
                                "Script '{}' succeeded ({} ms).",
                                res.script_name, res.duration_ms
                            )
                        },
                    );
                } else {
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!(
                                "Kịch bản '{}' lỗi: {}",
                                res.script_name,
                                res.error.as_deref().unwrap_or("unknown")
                            )
                        } else {
                            format!(
                                "Script '{}' failed: {}",
                                res.script_name,
                                res.error.as_deref().unwrap_or("unknown")
                            )
                        },
                    );
                }
                self.last_script_result = Some(res);
                Task::none()
            }
            Message::ToggleVisualBuilder => {
                self.show_visual_builder = !self.show_visual_builder;
                Task::none()
            }
            Message::VisualActionKindSelected(k) => {
                self.visual_kind = k;
                self.visual_arg1.clear();
                self.visual_arg2.clear();
                self.visual_arg3.clear();
                Task::none()
            }
            Message::VisualArg1Changed(v) => {
                self.visual_arg1 = v;
                Task::none()
            }
            Message::VisualArg2Changed(v) => {
                self.visual_arg2 = v;
                Task::none()
            }
            Message::VisualArg3Changed(v) => {
                self.visual_arg3 = v;
                Task::none()
            }
            Message::AddVisualAction => {
                let action = match self.visual_kind {
                    VisualActionKind::BackupWorlds => VisualAction::BackupWorlds {
                        world_name: self.visual_arg1.trim().to_string(),
                    },
                    VisualActionKind::UpdateAllMods => VisualAction::UpdateAllMods,
                    VisualActionKind::InstallModrinthMod => VisualAction::InstallModrinthMod {
                        slug: self.visual_arg1.trim().to_string(),
                    },
                    VisualActionKind::ToggleMod => VisualAction::ToggleMod {
                        filename: self.visual_arg1.trim().to_string(),
                        enabled: !self.visual_arg2.trim().eq_ignore_ascii_case("false"),
                    },
                    VisualActionKind::SetRam => VisualAction::SetRam {
                        min_mb: self.visual_arg1.trim().parse().unwrap_or(2048),
                        max_mb: self.visual_arg2.trim().parse().unwrap_or(4096),
                    },
                    VisualActionKind::SetJvmArgs => VisualAction::SetJvmArgs {
                        args: self.visual_arg1.trim().to_string(),
                    },
                    VisualActionKind::WriteOption => VisualAction::WriteOption {
                        relative_path: if self.visual_arg1.trim().is_empty() {
                            "options.txt".to_string()
                        } else {
                            self.visual_arg1.trim().to_string()
                        },
                        key: self.visual_arg2.trim().to_string(),
                        value: self.visual_arg3.trim().to_string(),
                    },
                    VisualActionKind::SyncDirectory => VisualAction::SyncDirectory {
                        source_dir: self.visual_arg1.trim().to_string(),
                        target_subpath: if self.visual_arg2.trim().is_empty() {
                            "config".to_string()
                        } else {
                            self.visual_arg2.trim().to_string()
                        },
                    },
                    VisualActionKind::LogMessage => VisualAction::LogMessage {
                        text: self.visual_arg1.clone(),
                    },
                };
                if let Some(s) = self.selected_script_mut() {
                    s.visual_actions.push(action);
                }
                self.visual_arg1.clear();
                self.visual_arg2.clear();
                self.visual_arg3.clear();
                Task::none()
            }
            Message::RemoveVisualAction(idx) => {
                if let Some(s) = self.selected_script_mut()
                    && idx < s.visual_actions.len()
                {
                    s.visual_actions.remove(idx);
                }
                Task::none()
            }
            Message::CompileVisualToCode => {
                let vi = self.i18n().is_vi();
                let compiled = self
                    .selected_script()
                    .map(|s| compile_visual_actions_to_rhai(&s.visual_actions));
                if let Some(code) = compiled {
                    self.script_editor_content = text_editor::Content::with_text(&code);
                    if let Some(s) = self.selected_script_mut() {
                        s.code = code;
                    }
                    let _ = self.script_store.save(&self.ctx.paths);
                    self.set_banner(
                        StatusKind::Success,
                        if vi {
                            "Đã sinh mã Rhai từ các bước trực quan và lưu lại!"
                        } else {
                            "Generated Rhai code from visual steps and saved!"
                        },
                    );
                }
                Task::none()
            }

            // Accounts
            Message::OfflineUsernameChanged(v) => {
                self.offline_username_input = v;
                Task::none()
            }
            Message::AddOfflineAccount => {
                let vi = self.i18n().is_vi();
                match Account::new_offline(&self.offline_username_input) {
                    Ok(acc) => {
                        let name = acc.username.clone();
                        self.accounts.add_or_update(acc);
                        let _ = self.accounts.save(&self.ctx.paths.accounts_file());
                        self.offline_username_input.clear();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đã thêm và kích hoạt tài khoản Offline '{name}'.")
                            } else {
                                format!("Added and activated Offline account '{name}'.")
                            },
                        );
                        return self.enqueue_account_avatar_tasks();
                    }
                    Err(e) => self.set_banner(StatusKind::Error, e.to_string()),
                }
                Task::none()
            }
            Message::StartMicrosoftAuth => {
                if self.ms_auth_busy {
                    return Task::none();
                }
                self.ms_auth_busy = true;
                let http = self.ctx.http.clone();
                let client_id = self.config.microsoft_client_id.clone();
                Task::perform(
                    async move {
                        start_microsoft_device_flow(&http, &client_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::MicrosoftDeviceCodeReady,
                )
            }
            Message::MicrosoftDeviceCodeReady(res) => {
                self.ms_auth_busy = false;
                match res {
                    Ok(code) => {
                        let url = code.verification_uri.clone();
                        self.ms_device_flow = Some(code);
                        let _ = open::that(&url);
                    }
                    Err(e) => self.set_banner(StatusKind::Error, e),
                }
                Task::none()
            }
            Message::MicrosoftPollTick => {
                let Some(flow) = &self.ms_device_flow else {
                    return Task::none();
                };
                let http = self.ctx.http.clone();
                let client_id = self.config.microsoft_client_id.clone();
                let device_code = flow.device_code.clone();
                Task::perform(
                    async move {
                        poll_microsoft_device_flow(&http, &client_id, &device_code)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::MicrosoftPollResult,
                )
            }
            Message::MicrosoftPollResult(res) => {
                match res {
                    Ok(DevicePollStatus::Pending) | Ok(DevicePollStatus::SlowDown) => {}
                    Ok(DevicePollStatus::Completed(acc)) => {
                        let vi = self.i18n().is_vi();
                        let name = acc.username.clone();
                        self.ms_device_flow = None;
                        self.accounts.add_or_update(acc);
                        let _ = self.accounts.save(&self.ctx.paths.accounts_file());
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đăng nhập Microsoft thành công: {name}!")
                            } else {
                                format!("Signed in to Microsoft: {name}!")
                            },
                        );
                    }
                    Err(e) => {
                        self.ms_device_flow = None;
                        self.set_banner(StatusKind::Error, e);
                    }
                }
                Task::none()
            }
            Message::CancelMicrosoftAuth => {
                self.ms_device_flow = None;
                Task::none()
            }
            Message::OpenUrl(url) => {
                if oxidemc_core::security::validate_external_browser_url(&url).is_ok() {
                    let _ = open::that(url);
                } else {
                    self.set_banner(
                        StatusKind::Error,
                        if self.i18n().is_vi() {
                            "Đã chặn liên kết ngoài không hợp lệ hoặc không an toàn."
                        } else {
                            "Blocked unsafe or malformed external URL."
                        },
                    );
                }
                Task::none()
            }
            Message::SelectAccount(id) => {
                self.accounts.active_account_id = Some(id);
                let _ = self.accounts.save(&self.ctx.paths.accounts_file());
                Task::none()
            }
            Message::RemoveAccount(id) => {
                let vi = self.i18n().is_vi();
                self.accounts.remove(&id);
                let _ = self.accounts.save(&self.ctx.paths.accounts_file());
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        "Đã xóa tài khoản."
                    } else {
                        "Account removed."
                    },
                );
                Task::none()
            }
            Message::RefreshMicrosoftAccount(id) => {
                let Some(acc) = self.accounts.accounts.iter().find(|a| a.id == id).cloned() else {
                    return Task::none();
                };
                let http = self.ctx.http.clone();
                let client_id = self.config.microsoft_client_id.clone();
                Task::perform(
                    async move {
                        refresh_microsoft_account(&http, &client_id, &acc)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::AccountRefreshed,
                )
            }
            Message::AccountRefreshed(res) => {
                let vi = self.i18n().is_vi();
                match res {
                    Ok(acc) => {
                        let name = acc.username.clone();
                        self.accounts.add_or_update(acc);
                        let _ = self.accounts.save(&self.ctx.paths.accounts_file());
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!("Đã làm mới phiên đăng nhập {name}.")
                            } else {
                                format!("Refreshed session for {name}.")
                            },
                        );
                    }
                    Err(e) => self.set_banner(StatusKind::Error, e),
                }
                Task::none()
            }

            // Console
            Message::ConsoleFilterChanged(f) => {
                self.console_filter = f;
                Task::none()
            }
            Message::ConsoleSearchChanged(s) => {
                self.console_search = s;
                Task::none()
            }
            Message::OpenConsoleErrors => {
                self.active_tab = NavTab::Console;
                self.console_filter = LogFilter::Error;
                Task::none()
            }
            Message::DismissCrashDiagnosis => {
                self.crash_diagnosis = None;
                Task::none()
            }
            Message::AnalyzeCrashNow => {
                let lang = self.lang();
                let vi = self.i18n().is_vi();
                let inst_dir = self
                    .selected_instance()
                    .map(|i| i.game_dir(&self.ctx.paths));
                self.crash_diagnosis = analyze_logs_localized(&self.logs, lang).or_else(|| {
                    inst_dir
                        .as_deref()
                        .and_then(latest_crash_report)
                        .and_then(|p| analyze_crash_report_file(&p, lang))
                });
                if let Some(diag) = &self.crash_diagnosis {
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Phát hiện lỗi: {} — {}", diag.title, diag.suggestion)
                        } else {
                            format!("Crash detected: {} — {}", diag.title, diag.suggestion)
                        },
                    );
                } else {
                    self.set_banner(
                        StatusKind::Success,
                        if vi {
                            "Không phát hiện dấu hiệu crash phổ biến nào trong log hiện tại."
                        } else {
                            "No common crash signatures detected in current logs."
                        },
                    );
                }
                Task::none()
            }
            Message::OpenLatestCrashReport => {
                let vi = self.i18n().is_vi();
                let found = self
                    .selected_instance()
                    .map(|i| i.game_dir(&self.ctx.paths))
                    .and_then(|d| latest_crash_report(&d));
                if let Some(path) = found {
                    let _ = open::that(&path);
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            format!("Đã mở crash report: {}", path.display())
                        } else {
                            format!("Opened crash report: {}", path.display())
                        },
                    );
                } else {
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            "Không tìm thấy tệp crash-reports/*.txt nào cho Instance đang chọn."
                        } else {
                            "No crash-reports/*.txt found for the selected Instance."
                        },
                    );
                }
                Task::none()
            }
            Message::CopyConsoleLogs => {
                let vi = self.i18n().is_vi();
                let text_blob = oxidemc_core::security::redact_sensitive_text(
                    &self
                        .logs
                        .iter()
                        .map(|e| {
                            format!(
                                "[{}] [{}] {}",
                                e.timestamp.format("%H:%M:%S"),
                                e.source,
                                e.message
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                let count = self.logs.len();
                self.set_banner(
                    StatusKind::Success,
                    if vi {
                        format!("Đã sao chép {count} dòng log vào clipboard.")
                    } else {
                        format!("Copied {count} log lines to clipboard.")
                    },
                );
                iced::clipboard::write(text_blob)
            }
            Message::ClearConsole => {
                self.logs.clear();
                self.crash_diagnosis = None;
                Task::none()
            }

            // Settings & Java
            Message::LanguageSelected(lang) => {
                self.config.language = lang;
                let _ = self.config.save(&self.ctx.paths.config_file());
                if self.crash_diagnosis.is_some() {
                    self.crash_diagnosis = analyze_logs_localized(&self.logs, lang);
                }
                self.set_banner(
                    StatusKind::Success,
                    match lang {
                        Language::En => "Language switched to English.",
                        Language::Vi => "Đã chuyển ngôn ngữ sang Tiếng Việt.",
                    },
                );
                Task::none()
            }
            Message::ToggleThemeMode => {
                self.config.theme = match self.config.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                };
                let _ = self.config.save(&self.ctx.paths.config_file());
                Task::none()
            }
            Message::DefaultMinRamChanged(v) => {
                self.config.default_min_ram_mb = v;
                if self.config.default_max_ram_mb < v {
                    self.config.default_max_ram_mb = v;
                }
                Task::none()
            }
            Message::DefaultMaxRamChanged(v) => {
                self.config.default_max_ram_mb = v.max(self.config.default_min_ram_mb);
                Task::none()
            }
            Message::DefaultJvmArgsChanged(v) => {
                self.config.default_jvm_args = v;
                Task::none()
            }
            Message::DownloadConcurrencyChanged(v) => {
                self.config.download_concurrency = v.clamp(1, 48);
                Task::none()
            }
            Message::AutoDownloadJavaToggled(v) => {
                self.config.auto_download_java = v;
                Task::none()
            }
            Message::CustomJavaPathChanged(v) => {
                self.custom_java_input = v.clone();
                let trimmed = v.trim();
                self.config.custom_java_path = if trimmed.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(trimmed))
                };
                Task::none()
            }
            Message::AutoOpenConsoleToggled(v) => {
                self.config.auto_open_console_on_launch = v;
                let _ = self.config.save(&self.ctx.paths.config_file());
                Task::none()
            }
            Message::EnableAotCacheToggled(v) => {
                self.config.enable_aot_cache = v;
                let _ = self.config.save(&self.ctx.paths.config_file());
                Task::none()
            }
            Message::AutoSyncCompanionToggled(v) => {
                self.config.auto_sync_companion_mod = v;
                let _ = self.config.save(&self.ctx.paths.config_file());
                Task::none()
            }
            Message::AutoCheckUpdatesToggled(v) => {
                self.config.auto_check_updates = v;
                let _ = self.config.save(&self.ctx.paths.config_file());
                Task::none()
            }
            Message::UpdateChannelSelected(channel) => {
                self.config.update_channel = channel;
                self.available_update = None;
                let _ = self.config.save(&self.ctx.paths.config_file());
                self.checking_updates = true;
                let http = self.ctx.http.clone();
                Task::perform(
                    async move {
                        check_for_updates_for_channel(&http, channel)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::UpdateCheckFinished,
                )
            }
            Message::CheckForUpdatesNow => {
                if self.checking_updates {
                    return Task::none();
                }
                self.checking_updates = true;
                let http = self.ctx.http.clone();
                let channel = self.config.update_channel;
                Task::perform(
                    async move {
                        check_for_updates_for_channel(&http, channel)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::UpdateCheckFinished,
                )
            }
            Message::UpdateCheckFinished(res) => {
                let vi = self.i18n().is_vi();
                let was_manual = self.checking_updates;
                self.checking_updates = false;
                match res {
                    Ok(Some(info)) => {
                        let ver = info.latest_version.clone();
                        self.available_update = Some(info);
                        if was_manual {
                            self.set_banner(
                                StatusKind::Info,
                                if vi {
                                    format!("Có bản cập nhật mới: v{ver}.")
                                } else {
                                    format!("New update available: v{ver}.")
                                },
                            );
                        }
                    }
                    Ok(None) => {
                        self.available_update = None;
                        if was_manual {
                            self.set_banner(
                                StatusKind::Success,
                                if vi {
                                    format!(
                                        "Bạn đang dùng phiên bản mới nhất (v{}).",
                                        oxidemc_core::APP_VERSION
                                    )
                                } else {
                                    format!(
                                        "You are on the latest version (v{}).",
                                        oxidemc_core::APP_VERSION
                                    )
                                },
                            );
                        }
                    }
                    Err(e) => {
                        if was_manual {
                            self.set_banner(
                                StatusKind::Error,
                                if vi {
                                    format!("Kiểm tra cập nhật thất bại: {e}")
                                } else {
                                    format!("Update check failed: {e}")
                                },
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::DownloadAndInstallUpdate => {
                let vi = self.i18n().is_vi();
                if self.updating_app {
                    return Task::none();
                }
                if self.running_game.is_some() {
                    self.set_banner(
                        StatusKind::Error,
                        if vi {
                            "Vui lòng dừng Minecraft trước khi cập nhật để OxideMC tự khởi động lại an toàn."
                        } else {
                            "Please stop Minecraft before updating so OxideMC can auto-restart safely."
                        },
                    );
                    return Task::none();
                }
                let Some(info) = self.available_update.clone() else {
                    return Task::none();
                };
                self.updating_app = true;
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!(
                            "Đang tải và xác thực SHA-256 OxideMC v{} (sẽ tự khởi động lại sau khi cài xong)...",
                            info.latest_version
                        )
                    } else {
                        format!(
                            "Downloading & verifying OxideMC v{} (will auto-restart once installed)...",
                            info.latest_version
                        )
                    },
                );
                let http = self.ctx.http.clone();
                let cache_dir = self.ctx.paths.cache_dir();
                let progress_tx = self.progress_tx.clone();
                let progress_tx_install = self.progress_tx.clone();
                Task::perform(
                    async move {
                        let path =
                            download_update_installer(&http, &cache_dir, &info, Some(progress_tx))
                                .await
                                .map_err(|e| e.to_string())?;
                        install_update_and_restart(&path, Some(progress_tx_install))
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::UpdateInstallFinished,
                )
            }
            Message::UpdateInstallFinished(res) => {
                let vi = self.i18n().is_vi();
                self.updating_app = false;
                self.clear_progress();
                match res {
                    Ok(UpdateInstallOutcome::Restarting(msg)) => {
                        self.set_banner(StatusKind::Success, msg);
                        return iced::exit();
                    }
                    Ok(UpdateInstallOutcome::ManualActionRequired(msg)) => {
                        self.set_banner(StatusKind::Info, msg);
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Cập nhật thất bại: {e}")
                        } else {
                            format!("Update failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::RunHooksToggled(v) => {
                self.config.run_automation_hooks = v;
                Task::none()
            }
            Message::SaveGlobalSettings => {
                let vi = self.i18n().is_vi();
                match self.config.save(&self.ctx.paths.config_file()) {
                    Ok(()) => self.set_banner(
                        StatusKind::Success,
                        if vi {
                            "Đã lưu cài đặt chung!"
                        } else {
                            "Settings saved!"
                        },
                    ),
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Lưu cài đặt lỗi: {e}")
                        } else {
                            format!("Failed to save settings: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::ToggleAdvancedSettings => {
                self.show_advanced_settings = !self.show_advanced_settings;
                Task::none()
            }
            Message::RefreshJavaRuntimes => {
                self.native_bridge_path = locate_native_bridge_lib();
                self.companion_mod_path = locate_companion_mod_jar();
                let runtimes_dir = self.ctx.paths.runtimes_dir();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let runtimes = discover_java_runtimes(&runtimes_dir);
                            let health = runtimes
                                .iter()
                                .map(|r| audit_runtime_dependencies(&r.path))
                                .collect();
                            (runtimes, health)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    |(r, h)| Message::JavaRuntimesLoaded(r, h, true),
                )
            }
            Message::JavaRuntimesLoaded(runtimes, health, notify) => {
                let vi = self.i18n().is_vi();
                self.java_runtimes = runtimes;
                self.java_health = health;
                if notify {
                    self.set_banner(
                        StatusKind::Info,
                        if vi {
                            format!(
                                "Tìm thấy {} phiên bản Java Runtime.",
                                self.java_runtimes.len()
                            )
                        } else {
                            format!("Detected {} Java Runtime(s).", self.java_runtimes.len())
                        },
                    );
                }
                Task::none()
            }
            Message::DownloadJavaRuntime(major) => {
                let vi = self.i18n().is_vi();
                if self.downloading_java.is_some() {
                    return Task::none();
                }
                self.downloading_java = Some(major);
                self.set_banner(
                    StatusKind::Info,
                    if vi {
                        format!("Đang tải Adoptium Temurin Java {major} JRE...")
                    } else {
                        format!("Downloading Adoptium Temurin Java {major} JRE...")
                    },
                );
                let http = self.ctx.http.clone();
                let runtimes_dir = self.ctx.paths.runtimes_dir();
                let progress_tx = self.progress_tx.clone();
                Task::perform(
                    async move {
                        install_adoptium_jre(&http, &runtimes_dir, major, Some(progress_tx))
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::JavaDownloadFinished,
                )
            }
            Message::JavaDownloadFinished(res) => {
                let vi = self.i18n().is_vi();
                self.downloading_java = None;
                self.clear_progress();
                match res {
                    Ok(rt) => {
                        self.java_runtimes = discover_java_runtimes(&self.ctx.paths.runtimes_dir());
                        self.java_health = self
                            .java_runtimes
                            .iter()
                            .map(|r| audit_runtime_dependencies(&r.path))
                            .collect();
                        self.set_banner(
                            StatusKind::Success,
                            if vi {
                                format!(
                                    "Đã cài xong Java {} ({}) tại {}",
                                    rt.major_version,
                                    rt.full_version,
                                    rt.path.display()
                                )
                            } else {
                                format!(
                                    "Installed Java {} ({}) at {}",
                                    rt.major_version,
                                    rt.full_version,
                                    rt.path.display()
                                )
                            },
                        );
                    }
                    Err(e) => self.set_banner(
                        StatusKind::Error,
                        if vi {
                            format!("Tải Java lỗi: {e}")
                        } else {
                            format!("Java install failed: {e}")
                        },
                    ),
                }
                Task::none()
            }
            Message::RunNativeBenchmark => {
                if self.benchmark_running {
                    return Task::none();
                }
                self.benchmark_running = true;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(run_self_benchmark)
                            .await
                            .unwrap_or_else(|_| run_self_benchmark())
                    },
                    Message::NativeBenchmarkFinished,
                )
            }
            Message::NativeBenchmarkFinished(rep) => {
                self.benchmark_running = false;
                self.set_banner(
                    StatusKind::Success,
                    format!("CPU Benchmark: {}", rep.summary_line()),
                );
                self.last_benchmark = Some(rep);
                Task::none()
            }
            Message::OpenDataDir => {
                let _ = open::that(&self.ctx.paths.root);
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = self.palette();
        let i18n = self.i18n();
        let sidebar = views::sidebar::view(self, p);

        let page_content: Element<'_, Message> = match self.active_tab {
            NavTab::Instances => views::instances::view(self, p),
            NavTab::Modrinth => views::modrinth::view(self, p),
            NavTab::Automation => views::automation::view(self, p),
            NavTab::Accounts => views::accounts::view(self, p),
            NavTab::Console => views::console::view(self, p),
            NavTab::Settings => views::settings::view(self, p),
        };

        let mut main_col = column![]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill);

        if let Some(upd) = &self.available_update {
            let base_update_btn = iced::widget::button(
                text(if self.updating_app {
                    i18n.t("Updating & Restarting...", "Đang cài & Tự khởi động lại...")
                } else {
                    i18n.t("Update & Auto-Restart", "Cập nhật & Tự khởi động lại")
                })
                .size(12),
            )
            .padding([6, 14]);
            let update_btn = if self.updating_app {
                base_update_btn.style(crate::theme::secondary_button(p))
            } else {
                base_update_btn
                    .style(crate::theme::primary_button(p))
                    .on_press(Message::DownloadAndInstallUpdate)
            };

            let tag_pill = if upd.prerelease {
                views::pill(
                    i18n.t("PRE-RELEASE", "THỬ NGHIỆM"),
                    iced::Color::from_rgba(p.warn.r, p.warn.g, p.warn.b, 0.18),
                    p.warn,
                )
            } else {
                views::pill(i18n.t("UPDATE", "CẬP NHẬT"), p.accent_soft, p.accent)
            };

            let update_bar = container(
                row![
                    tag_pill,
                    text(if i18n.is_vi() {
                        format!(
                            "Phiên bản v{} đã sẵn sàng (hiện tại v{}) — tự động khởi động lại sau khi cài",
                            upd.latest_version, upd.current_version
                        )
                    } else {
                        format!(
                            "OxideMC v{} is ready (current v{}) — auto-restarts once installed",
                            upd.latest_version, upd.current_version
                        )
                    })
                    .size(13)
                    .color(p.text)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                    iced::widget::button(text(i18n.t("Release Notes", "Chi tiết")).size(12))
                        .padding([6, 11])
                        .style(crate::theme::ghost_button(p))
                        .on_press(Message::OpenUrl(upd.release_url.clone())),
                    update_btn,
                ]
                .align_y(iced::Alignment::Center)
                .spacing(10),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .clip(true)
            .style(crate::theme::banner_style(p, p.accent, p.card));

            main_col = main_col.push(update_bar);
        }

        if let Some(banner) = &self.banner {
            let (accent, bg, fg) = match banner.kind {
                StatusKind::Success => (p.accent, p.accent_soft, p.text),
                StatusKind::Error => (
                    p.danger,
                    iced::Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.13),
                    p.danger,
                ),
                StatusKind::Info => (p.border, p.card, p.text_secondary),
            };
            let banner_bar = container(
                row![
                    text(&banner.text)
                        .size(13)
                        .color(fg)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                    iced::widget::button(text(i18n.t("Dismiss", "Đóng")).size(12))
                        .on_press(Message::DismissBanner)
                        .style(crate::theme::ghost_button(p))
                        .padding([4, 10]),
                ]
                .align_y(iced::Alignment::Center)
                .spacing(10),
            )
            .padding([9, 14])
            .width(Length::Fill)
            .clip(true)
            .style(crate::theme::banner_style(p, accent, bg));

            main_col = main_col.push(banner_bar);
        }

        main_col = main_col.push(page_content);

        let main_pane = container(main_col)
            .padding([18, 20])
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(page_bg(p));

        row![sidebar, main_pane]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
