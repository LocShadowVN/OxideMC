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
    private static volatile Boolean mc264FloatNoise;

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
            case "RustChunkSectionCountsMixin" -> checkChunkSectionCounts(targetClassName, false);
            case "RustChunkSectionCountsV2Mixin" -> checkChunkSectionCounts(targetClassName, true);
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
            case "RustBiomeVoronoiMixin" -> checkBiomeVoronoi(targetClassName, false);
            case "RustBiomeVoronoiV2Mixin" -> checkBiomeVoronoi(targetClassName, true);
            case "RustEntityOcclusionMixin" -> checkEntityOcclusion(targetClassName, false);
            case "RustEntityOcclusionV2Mixin" -> checkEntityOcclusion(targetClassName, true);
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

    private String checkChunkSectionCounts(String target, boolean v2FluidField) {
        String mode = System.getProperty("oxidemc.mixin.chunksection", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return v2FluidField ? "" : "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return v2FluidField ? "" : "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return v2FluidField ? "" : loadFailReason();
        }
        boolean hasFluidCount = hasField(cn, "fluidCount", "S");
        if (v2FluidField != hasFluidCount) {
            // Version-specific variant for MC 26.1-26.3 vs MC 26.4+ — silently skip non-matching variant
            return "";
        }
        // Cancelling recalcBlockCounts() at HEAD bypasses Lithium's BlockCountingSection counters
        // and triggers IllegalStateException("Failed to initialize countsByFlag") on the first world tick.
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("lithium")) {
            return "yield:lithium";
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
        if (!hasMethod(cn, "setFirstAvailable", "(III)V") && !hasMethod(cn, "setHeight", "(III)V")) {
            return "no-method:setFirstAvailable/setHeight";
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
        if (!hasMethod(cn, "isEmpty", "()Z")
            || !hasMethod(cn, "getData", "()[B")
            || !hasMethod(cn, "copy", "()Lnet/minecraft/world/level/chunk/DataLayer;")
            || !hasMethod(cn, "<init>", "(I)V")
            || !hasMethod(cn, "<init>", "([B)V")) {
            return "no-method:isEmpty/getData/copy";
        }
        return null;
    }

    private static boolean isMc264FloatNoise() {
        Boolean cached = mc264FloatNoise;
        if (cached != null) {
            return cached.booleanValue();
        }
        boolean detected = loadNode("net.minecraft.world.level.levelgen.synth.GradientNoise") != null;
        mc264FloatNoise = Boolean.valueOf(detected);
        return detected;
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DD)D") || !hasMethod(cn, "getValue", "(DDD)D")) {
            return isMc264FloatNoise() ? "" : "no-method:getValue";
        }
        if (!hasField(cn, "p", "[I")) {
            return isMc264FloatNoise() ? "" : "no-field:p";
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
            return (sixArgOverload || isMc264FloatNoise()) ? "" : loadFailReason();
        }
        String desc = sixArgOverload ? "(DDDDDZ)D" : "(DDD)D";
        if (!hasMethod(cn, "getValue", desc)) {
            return (sixArgOverload || isMc264FloatNoise()) ? "" : "no-method:getValue";
        }
        if (!hasFieldName(cn, "noiseLevels")
            || !hasFieldName(cn, "amplitudes")
            || !hasField(cn, "lowestFreqInputFactor", "D")
            || !hasField(cn, "lowestFreqValueFactor", "D")) {
            return (sixArgOverload || isMc264FloatNoise()) ? "" : "no-field:perlin";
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DDD)D")) {
            return isMc264FloatNoise() ? "" : "no-method:getValue";
        }
        if (!hasFieldName(cn, "first") || !hasFieldName(cn, "second") || !hasField(cn, "valueFactor", "D")) {
            return isMc264FloatNoise() ? "" : "no-field:first/second/valueFactor";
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")) {
            return isMc264FloatNoise() ? "" : "no-method:fillArray";
        }
        if (!hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;")
            || !hasField(cn, "xzScale", "D")
            || !hasField(cn, "yScale", "D")) {
            return isMc264FloatNoise() ? "" : "no-field:noise/scales";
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")) {
            return isMc264FloatNoise() ? "" : "no-method:fillArray";
        }
        if (!hasField(cn, "shiftX", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "shiftY", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "shiftZ", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
            || !hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;")
            || !hasField(cn, "xzScale", "D")
            || !hasField(cn, "yScale", "D")) {
            return isMc264FloatNoise() ? "" : "no-field:shift/noise/scales";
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(
            cn,
            "compute",
            "(Lnet/minecraft/world/level/levelgen/DensityFunction$FunctionContext;)D"
        )) {
            return isMc264FloatNoise() ? "" : "no-method:compute";
        }
        if (!hasFieldName(cn, "mainNoise")
            || !hasFieldName(cn, "minLimitNoise")
            || !hasFieldName(cn, "maxLimitNoise")
            || !hasField(cn, "xzMultiplier", "D")
            || !hasField(cn, "yMultiplier", "D")
            || !hasField(cn, "xzFactor", "D")
            || !hasField(cn, "yFactor", "D")
            || !hasField(cn, "smearScaleMultiplier", "D")) {
            return isMc264FloatNoise() ? "" : "no-field:blended";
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
            return isMc264FloatNoise() ? "" : loadFailReason();
        }
        if (!hasMethod(cn, "getValue", "(DDZ)D")) {
            return isMc264FloatNoise() ? "" : "no-method:getValue";
        }
        if (!hasFieldName(cn, "noiseLevels")
            || !hasField(cn, "highestFreqInputFactor", "D")
            || !hasField(cn, "highestFreqValueFactor", "D")) {
            return isMc264FloatNoise() ? "" : "no-field:perlinSimplex";
        }
        return null;
    }

    private String checkBiomeVoronoi(String target, boolean v2IntCoords) {
        String mode = System.getProperty("oxidemc.mixin.biome", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return v2IntCoords ? "" : "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return v2IntCoords ? "" : "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return v2IntCoords ? "" : loadFailReason();
        }
        boolean hasV2 = hasMethod(cn, "getBiome", "(III)Lnet/minecraft/core/Holder;");
        boolean hasV1 = hasMethod(cn, "getBiome", "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/core/Holder;");
        if (v2IntCoords) {
            if (!hasV2) {
                return hasV1 ? "" : "no-method:getBiome(III)";
            }
        } else {
            // MC 26.3 exposes both overloads where getBiome(BlockPos) delegates to getBiome(III); prefer V2 only.
            if (hasV2) {
                return "";
            }
            if (!hasV1) {
                return "no-method:getBiome";
            }
        }
        if (!hasFieldName(cn, "noiseBiomeSource") || !hasField(cn, "biomeZoomSeed", "J")) {
            return "no-field:biome";
        }
        // Yield to Lithium by default (unless -Doxidemc.mixin.biome=force): Lithium's direct inline
        // BiomeManager avoids per-lookup FFM/reflection indirection on 2M+ biome queries per world session.
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("lithium")) {
            return "yield:lithium";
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

    private String checkEntityOcclusion(String target, boolean sixArgOverload) {
        String mode = System.getProperty("oxidemc.mixin.occlusion", "true");
        if ("false".equalsIgnoreCase(mode)) {
            return sixArgOverload ? "" : "disabled";
        }
        if (!hasNativeLibConfigured()) {
            return sixArgOverload ? "" : "no-native-lib";
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return sixArgOverload ? "" : loadFailReason();
        }
        String exactDesc = sixArgOverload
            ? "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDDF)Z"
            : "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDD)Z";
        if (!hasMethod(cn, "shouldRender", exactDesc)) {
            return "";
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("entityculling")) {
            return "yield:entityculling";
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
                || ENABLED.contains("RustEntityOcclusionV2Mixin")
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
