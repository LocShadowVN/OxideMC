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
import org.spongepowered.asm.service.MixinService;

/**
 * Self-verifying Mixin Config Plugin for Oxide Companion Mod.
 *
 * Before Sponge Mixin weaves any hook, this plugin inspects the runtime Minecraft bytecode via
 * ASM {@link ClassNode} to guarantee every target class, method descriptor, and shadowed field
 * matches the active Minecraft build — preventing version-mismatch crashes while auto-disabling
 * hooks superseded by user-installed mods (ModernFix, LazyDFU, EntityCulling).
 */
public final class OxideMixinPlugin implements IMixinConfigPlugin {
    private static final List<String> ENABLED = Collections.synchronizedList(new ArrayList<>());
    private static final List<String> SKIPPED = Collections.synchronizedList(new ArrayList<>());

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

        boolean apply = switch (shortName) {
            case "LazyDataFixerMixin" -> checkLazyDfu(targetClassName);
            case "RustBitStorageMixin" -> checkBitStorage(targetClassName);
            case "RustChunkSectionCountsMixin" -> checkChunkSectionCounts(targetClassName);
            case "RustDataLayerMixin" -> checkDataLayer(targetClassName);
            case "RustPerlinNoiseMixin" -> checkPerlinNoise(targetClassName, false);
            case "RustPerlinNoiseExMixin" -> checkPerlinNoise(targetClassName, true);
            case "RustNormalNoiseMixin" -> checkNormalNoise(targetClassName);
            case "RustBlendedNoiseMixin" -> checkBlendedNoise(targetClassName);
            case "RustPerlinSimplexNoiseMixin" -> checkPerlinSimplex(targetClassName);
            case "RustSimplexNoiseMixin" -> checkSingleSimplex(targetClassName);
            case "RustBiomeVoronoiMixin" -> checkBiomeVoronoi(targetClassName);
            case "RustEntityOcclusionMixin" -> checkEntityOcclusion(targetClassName);
            case "RustBlockEntityOcclusionMixin" -> checkBlockEntityOcclusion(targetClassName, false);
            case "RustBlockEntityOcclusionV2Mixin" -> checkBlockEntityOcclusion(targetClassName, true);
            case "FastParticleCullMixin" -> checkParticleCull(targetClassName);
            case "OxideDebugFpsHudMixin", "OxideDebugHudMixin" -> checkDebugHud(targetClassName);
            default -> false;
        };

        if (apply) {
            ENABLED.add(shortName);
        } else {
            SKIPPED.add(shortName);
        }
        return apply;
    }

    private boolean checkLazyDfu(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.lazydfu", "true"))) {
            return false;
        }
        if (isModLoaded("modernfix") || isModLoaded("lazydfu")) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null && hasMethod(
            cn,
            "optimize",
            "(Ljava/util/Set;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;"
        );
    }

    private boolean checkBitStorage(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.bitstorage", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(cn, "unpack", "([I)V")
            && hasField(cn, "data", "[J")
            && hasField(cn, "bits", "I")
            && hasField(cn, "size", "I");
    }

    private boolean checkChunkSectionCounts(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.chunksection", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(cn, "recalcBlockCounts", "()V")
            && hasField(cn, "nonEmptyBlockCount", "S")
            && hasField(cn, "tickingBlockCount", "S")
            && hasField(cn, "tickingFluidCount", "S")
            && hasFieldName(cn, "states");
    }

    private boolean checkDataLayer(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.lighting", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null && hasMethod(cn, "packFilled", "(I)[B");
    }

    private boolean checkSingleSimplex(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(cn, "getValue", "(DD)D")
            && hasMethod(cn, "getValue", "(DDD)D")
            && hasField(cn, "p", "[I");
    }

    private boolean checkPerlinNoise(String target, boolean sixArgOverload) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        String desc = sixArgOverload ? "(DDDDDZ)D" : "(DDD)D";
        return cn != null
            && hasMethod(cn, "getValue", desc)
            && hasFieldName(cn, "noiseLevels")
            && hasFieldName(cn, "amplitudes")
            && hasField(cn, "lowestFreqInputFactor", "D")
            && hasField(cn, "lowestFreqValueFactor", "D");
    }

    private boolean checkNormalNoise(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(cn, "getValue", "(DDD)D")
            && hasFieldName(cn, "first")
            && hasFieldName(cn, "second")
            && hasField(cn, "valueFactor", "D");
    }

    private boolean checkBlendedNoise(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(
                cn,
                "compute",
                "(Lnet/minecraft/world/level/levelgen/DensityFunction$FunctionContext;)D"
            )
            && hasFieldName(cn, "mainNoise")
            && hasFieldName(cn, "minLimitNoise")
            && hasFieldName(cn, "maxLimitNoise")
            && hasField(cn, "xzMultiplier", "D")
            && hasField(cn, "yMultiplier", "D")
            && hasField(cn, "xzFactor", "D")
            && hasField(cn, "yFactor", "D")
            && hasField(cn, "smearScaleMultiplier", "D");
    }

    private boolean checkPerlinSimplex(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.noise", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(cn, "getValue", "(DDZ)D")
            && hasFieldName(cn, "noiseLevels")
            && hasField(cn, "highestFreqInputFactor", "D")
            && hasField(cn, "highestFreqValueFactor", "D");
    }

    private boolean checkBiomeVoronoi(String target) {
        String mode = System.getProperty("oxidemc.mixin.biome", "true");
        if ("false".equalsIgnoreCase(mode) || !hasNativeLibConfigured()) {
            return false;
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("lithium")) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null
            && hasMethod(
                cn,
                "getBiome",
                "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/core/Holder;"
            )
            && hasFieldName(cn, "noiseBiomeSource")
            && hasField(cn, "biomeZoomSeed", "J");
    }

    private boolean checkDebugHud(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.hud", "true"))) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null && hasMethod(
            cn,
            "display",
            "(Lnet/minecraft/client/gui/components/debug/DebugScreenDisplayer;Lnet/minecraft/world/level/Level;Lnet/minecraft/world/level/chunk/LevelChunk;Lnet/minecraft/world/level/chunk/LevelChunk;)V"
        );
    }

    private boolean checkEntityOcclusion(String target) {
        String mode = System.getProperty("oxidemc.mixin.occlusion", "true");
        if ("false".equalsIgnoreCase(mode) || !hasNativeLibConfigured()) {
            return false;
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("entityculling")) {
            return false;
        }
        ClassNode cn = loadNode(target);
        return cn != null && hasMethod(
            cn,
            "shouldRender",
            "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDD)Z"
        );
    }

    private boolean checkBlockEntityOcclusion(String target, boolean fourArgOverload) {
        String mode = System.getProperty("oxidemc.mixin.occlusion", "true");
        if ("false".equalsIgnoreCase(mode) || !hasNativeLibConfigured()) {
            return false;
        }
        if (!"force".equalsIgnoreCase(mode) && isModLoaded("entityculling")) {
            return false;
        }
        ClassNode cn = loadNode(target);
        if (cn == null) {
            return false;
        }
        String exactDesc = fourArgOverload
            ? "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;Z)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;"
            : "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;";
        return hasMethod(cn, "tryExtractRenderState", exactDesc);
    }

    private boolean checkParticleCull(String target) {
        if ("false".equalsIgnoreCase(System.getProperty("oxidemc.mixin.particles", "true"))) {
            return false;
        }
        if (!hasNativeLibConfigured()) {
            return false;
        }
        ClassNode cn = loadNode(target);
        ClassNode particleNode = loadNode("net.minecraft.client.particle.Particle");
        return cn != null
            && particleNode != null
            && hasMethod(cn, "add", "(Lnet/minecraft/client/particle/Particle;)V")
            && hasField(particleNode, "x", "D")
            && hasField(particleNode, "y", "D")
            && hasField(particleNode, "z", "D");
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

    private static ClassNode loadNode(String className) {
        try {
            return MixinService.getService().getBytecodeProvider().getClassNode(className, false);
        } catch (Throwable ignored) {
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
                || ENABLED.contains("RustBlockEntityOcclusionV2Mixin");
        }
    }

    public static int enabledCount() {
        return ENABLED.size();
    }

    public static String summary() {
        return ENABLED.size() + " enabled " + ENABLED + ", " + SKIPPED.size() + " skipped " + SKIPPED;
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
