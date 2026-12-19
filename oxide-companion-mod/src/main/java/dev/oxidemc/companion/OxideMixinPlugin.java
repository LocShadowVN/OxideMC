package dev.oxidemc.companion;

import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Set;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.FieldNode;
import org.objectweb.asm.tree.MethodNode;
import org.spongepowered.asm.mixin.extensibility.IMixinConfigPlugin;
import org.spongepowered.asm.mixin.extensibility.IMixinInfo;
import org.spongepowered.asm.service.IClassBytecodeProvider;
import org.spongepowered.asm.service.MixinService;

/**
 * Self-verifying Mixin Config Plugin for Oxide Companion Mod (ABI v8, MC 26.x+ unobfuscated).
 *
 * Inspects runtime Minecraft bytecode via ASM {@link ClassNode} before weaving each Mixin so
 * every target class, method descriptor, and shadowed field matches 100% — never crashing on
 * version differences while keeping Rust Mixins ACTIVE by default (including Voronoi Biomes
 * alongside Lithium and LazyDFU alongside ModernFix via priority 1200).
 */
public final class OxideMixinPlugin implements IMixinConfigPlugin {
    private static final List<String> ENABLED = Collections.synchronizedList(new ArrayList<>());
    private static final List<String> YIELDED = Collections.synchronizedList(new ArrayList<>());
    private static final List<String> SKIPPED = Collections.synchronizedList(new ArrayList<>());
    private static volatile String lastLoadError;
    private static volatile boolean loggedLoadError;

    private boolean globalEnabled = true;

    @Override
    public void onLoad(String mixinPackage) {
        this.globalEnabled = !"false".equalsIgnoreCase(System.getProperty("oxidemc.mixins", "true"));
    }

    @Override
    public String getRefMapperConfig() {
        return null;
    }

    @Override
    public boolean shouldApplyMixin(String targetClassName, String mixinClassName) {
        String shortName = mixinClassName.substring(mixinClassName.lastIndexOf('.') + 1);
        if (!globalEnabled) {
            SKIPPED.add(shortName + "(disabled)");
            return false;
        }

        // Returns null when approved, "" when silently skipping an alternate-MC overload,
        // "yield:<mod>" when intentionally yielding, or "<reason>" when incompatible.
        String rejectReason = switch (shortName) {
            case "LazyDataFixerMixin" -> checkLazyDfu(targetClassName);
            case "RustBitStorageMixin" -> checkBitStorage(targetClassName);
            case "RustChunkSectionCountsMixin" -> checkChunkSectionCounts(targetClassName);
            case "RustHeightmapMixin" -> checkHeightmap(targetClassName);
            case "RustDataLayerMixin" -> checkDataLayer(targetClassName);
            case "RustPerlinNoiseMixin" -> checkPerlinNoise(targetClassName, false);
            case "RustPerlinNoiseExMixin" -> checkPerlinNoise(targetClassName, true);
            case "RustNormalNoiseMixin" -> checkNormalNoise(targetClassName);
            case "RustDensityNoiseBatchMixin" -> checkDensityNoiseBatch(targetClassName);
            case "RustShiftedNoiseBatchMixin" -> checkShiftedNoiseBatch(targetClassName);
            case "RustBlendedNoiseMixin" -> checkBlendedNoise(targetClassName);
            case "RustPerlinSimplexNoiseMixin" -> checkPerlinSimplex(targetClassName);
            case "RustSimplexNoiseMixin" -> checkSingleSimplex(targetClassName);
            case "RustBiomeVoronoiMixin" -> checkBiomeVoronoi(targetClassName);
            case "RustEntityOcclusionMixin" -> checkEntityOcclusion(targetClassName);
            case "RustBlockEntityOcclusionMixin" -> checkBlockEntityOcclusion(targetClassName, 3);
            case "RustBlockEntityOcclusionV2Mixin" -> checkBlockEntityOcclusion(targetClassName, 4);
            case "RustBlockEntityOcclusionV3Mixin" -> checkBlockEntityOcclusion(targetClassName, 5);
            case "FastParticleCullMixin" -> checkParticleCull(targetClassName);
            case "OxideDebugFpsHudMixin", "OxideDebugHudMixin" -> checkDebugHud(targetClassName);
            default -> "unknown";
        };

        if (rejectReason == null) {
            ENABLED.add(shortName);
            return true;
        }
        if (rejectReason.isEmpty()) {
            // Non-matching alternate overload for another MC minor release — keep console clean
            return false;
        }
        if (rejectReason.startsWith("yield:")) {
            YIELDED.add(shortName + "(" + rejectReason + ")");
        } else {
            SKIPPED.add(shortName + "(" + rejectReason + ")");
        }
        return false;
    }

    private String checkLazyDfu(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.lazydfu", "true"))) {
            return "disabled";
        }
        if (isModLoaded("lazydfu")) {
            return "yield:lazydfu";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(
            cn,
            "optimize",
            "(Ljava/util/Set;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;"
        )) {
            return "no-method:optimize";
        }
        return null;
    }

    private String checkBitStorage(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.bitstorage", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "unpack", "([I)V")) {
            return "no-method:unpack";
        }
        if (!hasField(cn, "data", "[J") || !hasField(cn, "bits", "I") || !hasField(cn, "size", "I")) {
            return "no-field:data/bits/size";
        }
        return null;
    }

    private String checkChunkSectionCounts(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.chunksection", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "recalcBlockCounts", "()V")) {
            return "no-method:recalcBlockCounts";
        }
        if (!hasField(cn, "nonEmptyBlockCount", "S")
            || !hasField(cn, "tickingBlockCount", "S")
            || !hasField(cn, "tickingFluidCount", "S")
            || !hasFieldName(cn, "states")) {
            return "no-field:counts/states";
        }
        return null;
    }

    private String checkHeightmap(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.heightmap", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "primeHeightmaps", "(Lnet/minecraft/world/level/chunk/ChunkAccess;Ljava/util/Set;)V")) {
            return "no-method:primeHeightmaps";
        }
        if (!hasMethod(cn, "setFirstAvailable", "(III)V")) {
            return "no-method:setFirstAvailable";
        }
        if (!hasField(cn, "isOpaque", "Ljava/util/function/Predicate;")) {
            return "no-field:isOpaque";
        }
        return null;
    }

    private String checkDataLayer(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.lighting", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasField(cn, "data", "[B") || !hasField(cn, "defaultValue", "I")) {
            return "no-field:data/defaultValue";
        }
        if (!hasMethod(cn, "getData", "()[B")
            || !hasMethod(cn, "copy", "()Lnet/minecraft/world/level/chunk/DataLayer;")
            || !hasMethod(cn, "<init>", "(I)V")
            || !hasMethod(cn, "<init>", "([B)V")) {
            return "no-method:getData/copy";
        }
        return null;
    }

    private String checkSingleSimplex(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DD)D") || !hasMethod(cn, "getValue", "(DDD)D")) {
            return "no-method:getValue";
        }
        if (!hasField(cn, "p", "[I")) {
            return "no-field:p";
        }
        return null;
    }

    private String checkPerlinNoise(String target, boolean sixArgOverload) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return sixArgOverload ? "" : loadFailReason();
        }
        String desc = sixArgOverload ? "(DDDDDZ)D" : "(DDD)D";
        if (!hasMethod(cn, "getValue", desc)) {
            // 6-arg overload was deprecated & removed in newer MC builds — don't report as skipped
            return sixArgOverload ? "" : "no-method:getValue";
        }
        if (!hasFieldName(cn, "noiseLevels")
            || !hasFieldName(cn, "amplitudes")
            || !hasField(cn, "lowestFreqInputFactor", "D")
            || !hasField(cn, "lowestFreqValueFactor", "D")) {
            return sixArgOverload ? "" : "no-field:perlin";
        }
        return null;
    }

    private String checkNormalNoise(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DDD)D")) {
            return "no-method:getValue";
        }
        if (!hasFieldName(cn, "first") || !hasFieldName(cn, "second") || !hasField(cn, "valueFactor", "D")) {
            return "no-field:first/second/valueFactor";
        }
        return null;
    }

    private String checkDensityNoiseBatch(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")) {
            return "no-method:fillArray";
        }
        if (!hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;")
            || !hasField(cn, "xzScale", "D")
            || !hasField(cn, "yScale", "D")) {
            return "no-field:noise/scales";
        }
        return null;
    }

    private String checkShiftedNoiseBatch(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")) {
            return "no-method:fillArray";
        }
        if (!hasField(cn, "shiftX", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "shiftY", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "shiftZ", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;")
            || !hasField(cn, "xzScale", "D")
            || !hasField(cn, "yScale", "D")) {
            return "no-field:shift/noise/scales";
        }
        return null;
    }

    private String checkBlendedNoise(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(
            cn,
            "compute",
            "(Lnet/minecraft/world/level/levelgen/DensityFunction$FunctionContext;)D"
        )) {
            return "no-method:compute";
        }
        if (!hasFieldName(cn, "mainNoise")
            || !hasFieldName(cn, "minLimitNoise")
            || !hasFieldName(cn, "maxLimitNoise")
            || !hasField(cn, "xzMultiplier", "D")
            || !hasField(cn, "yMultiplier", "D")
            || !hasField(cn, "xzFactor", "D")
            || !hasField(cn, "yFactor", "D")
            || !hasField(cn, "smearScaleMultiplier", "D")) {
            return "no-field:blended";
        }
        return null;
    }

    private String checkPerlinSimplex(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DDZ)D")) {
            return "no-method:getValue";
        }
        if (!hasFieldName(cn, "noiseLevels")
            || !hasField(cn, "highestFreqInputFactor", "D")
            || !hasField(cn, "highestFreqValueFactor", "D")) {
            return "no-field:perlinSimplex";
        }
        return null;
    }

    private String checkBiomeVoronoi(String target) {
        String mode = System.getProperty("oxidemc.mixin.biome", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        // Only yield to Lithium if the user explicitly opts out via -Doxidemc.mixin.biome=yield;
        // default priority=1200 weaves cleanly on top of Lithium's BiomeManager without conflict.
        if ("yield".equalsIgnoreCase(mode) && isModLoaded("lithium")) {
            return "yield:lithium";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(
            cn,
            "getBiome",
            "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/core/Holder;"
        )) {
            return "no-method:getBiome";
        }
        if (!hasFieldName(cn, "noiseBiomeSource") || !hasField(cn, "biomeZoomSeed", "J")) {
            return "no-field:biome";
        }
        return null;
    }

    private String checkDebugHud(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.hud", "true"))) {
            return "disabled";
        }
        ClassNode cn = loadNode(target);
        if (cn == null || !hasMethod(
            cn,
            "display",
            "(Lnet/minecraft/client/gui/components/debug/DebugScreenDisplayer;Lnet/minecraft/world/level/Level;Lnet/minecraft/world/level/chunk/LevelChunk;Lnet/minecraft/world/level/chunk/LevelChunk;)V"
        )) {
            return "";
        }
        return null;
    }

    private String checkEntityOcclusion(String target) {
        String mode = System.getProperty("oxidemc.mixin.occlusion", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("entityculling")) {
            return "yield:entityculling";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        if (!hasMethod(
            cn,
            "shouldRender",
            "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDD)Z"
        )) {
            return "no-method:shouldRender";
        }
        return null;
    }

    private String checkBlockEntityOcclusion(String target, int argCount) {
        String mode = System.getProperty("oxidemc.mixin.occlusion", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("entityculling")) {
            // Only log yield once for the primary variant
            return argCount == 3 ? "yield:entityculling" : "";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return "";
        }
        String exactDesc = switch (argCount) {
            case 3 -> "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;";
            case 4 -> "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;Z)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;";
            case 5 -> "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;ZLnet/minecraft/client/renderer/culling/Frustum;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;";
            default -> "";
        };
        return hasMethod(cn, "tryExtractRenderState", exactDesc) ? null : "";
    }

    private String checkParticleCull(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.particles", "true"))) {
            return "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return loadFailReason();
        }
        ClassNode particleNode = loadNode("net.minecraft.client.particle.Particle");
        if (particleNode == null) {
            return loadFailReason();
        }
        if (!hasMethod(cn, "add", "(Lnet/minecraft/client/particle/Particle;)V")) {
            return "no-method:add";
        }
        if (!hasField(particleNode, "x", "D")
            || !hasField(particleNode, "y", "D")
            || !hasField(particleNode, "z", "D")) {
            return "no-field:particle-xyz";
        }
        return null;
    }

    private static boolean hasNativeLibConfigured() {
        String lib = System.getProperty("oxidemc.native.lib");
        return lib != null && !lib.isBlank();
    }

    private static boolean isModLoaded(String modId) {
        try {
            Class<?> loaderCls = Class.forName("net.fabricmc.loader.api.FabricLoader");
            Method getInst = loaderCls.getMethod("getInstance");
            Object loader = getInst.invoke(null);
            Method isLoaded = loaderCls.getMethod("isModLoaded", String.class);
            return ((Boolean) isLoaded.invoke(loader, modId)).booleanValue();
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static String loadFailReason() {
        String err = lastLoadError;
        return err != null ? err : "no-class";
    }

    private static ClassNode loadNode(String className) {
        lastLoadError = null;
        try {
            IClassBytecodeProvider provider = MixinService.getService().getBytecodeProvider();
            if (provider == null) {
                lastLoadError = "no-bytecode-provider";
                return null;
            }
            try {
                return provider.getClassNode(className, false);
            } catch (NoSuchMethodError e) {
                return provider.getClassNode(className);
            }
        } catch (ClassNotFoundException e) {
            lastLoadError = "no-class";
            return null;
        } catch (Throwable t) {
            lastLoadError = "load-err:" + t.getClass().getSimpleName();
            if (!loggedLoadError) {
                loggedLoadError = true;
                System.err.println(
                    "[OxideCompanion] Mixin bytecode probe failed for " + className
                        + ": " + t.getClass().getName() + ": " + t.getMessage()
                );
            }
            return null;
        }
    }

    private static boolean hasMethod(ClassNode cn, String name, String desc) {
        if (cn.methods == null) {
            return false;
        }
        for (MethodNode m : cn.methods) {
            if (name.equals(m.name) && desc.equals(m.desc)) {
                return true;
            }
        }
        return false;
    }

    private static boolean hasField(ClassNode cn, String name, String desc) {
        if (cn.fields == null) {
            return false;
        }
        for (FieldNode f : cn.fields) {
            if (name.equals(f.name) && desc.equals(f.desc)) {
                return true;
            }
        }
        return false;
    }

    private static boolean hasFieldName(ClassNode cn, String name) {
        if (cn.fields == null) {
            return false;
        }
        for (FieldNode f : cn.fields) {
            if (name.equals(f.name)) {
                return true;
            }
        }
        return false;
    }

    public static boolean needsWorldOcclusionScanner() {
        synchronized (ENABLED) {
            return ENABLED.contains("RustEntityOcclusionMixin")
                || ENABLED.contains("RustBlockEntityOcclusionMixin")
                || ENABLED.contains("RustBlockEntityOcclusionV2Mixin")
                || ENABLED.contains("RustBlockEntityOcclusionV3Mixin")
                || (ENABLED.contains("FastParticleCullMixin") && !isModLoaded("entityculling"));
        }
    }

    public static int enabledCount() {
        return ENABLED.size();
    }

    public static String summary() {
        StringBuilder sb = new StringBuilder();
        sb.append(ENABLED.size()).append(" enabled ").append(ENABLED);
        if (!YIELDED.isEmpty()) {
            sb.append(" | ").append(YIELDED.size()).append(" yielded ").append(YIELDED);
        }
        if (!SKIPPED.isEmpty()) {
            sb.append(" | ").append(SKIPPED.size()).append(" skipped ").append(SKIPPED);
        }
        return sb.toString();
    }

    @Override
    public void acceptTargets(Set<String> myTargets, Set<String> otherTargets) {}

    @Override
    public List<String> getMixins() {
        return null;
    }

    @Override
    public void preApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {}

    @Override
    public void postApply(String targetClassName, ClassNode targetClass, String mixinClassName, IMixinInfo mixinInfo) {}
}
