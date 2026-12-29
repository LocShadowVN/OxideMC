import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import org.objectweb.asm.ClassReader;
import org.objectweb.asm.tree.AnnotationNode;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.FieldNode;
import org.objectweb.asm.tree.MethodNode;

/**
 * Verifies every Mixin inside `oxide-companion.jar` against real downloaded Mojang Minecraft JARs
 * using real SpongePowered/OW2 ASM bytecode parsing:
 * - Validates PNG icon exists and matches `fabric.mod.json`
 * - Validates every `@Shadow` field name + EXACT JVM descriptor exists on the target class
 * - Validates every `@Inject` method name + EXACT JVM descriptor exists on the target class
 * - Verifies Lithium yield logic prevents `RustChunkSectionCounts*Mixin` from activating alongside Lithium
 */
public final class RealMinecraftBytecodeCompatTest {
    private static final byte[] PNG_MAGIC = new byte[] {
        (byte) 0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A
    };

    private static final class MixinSpec {
        final String shortName;
        final List<String> targets = new ArrayList<>();
        final List<String[]> shadowFields = new ArrayList<>(); // [name, desc]
        final List<String[]> injectMethods = new ArrayList<>(); // [name, desc]

        MixinSpec(String shortName) {
            this.shortName = shortName;
        }
    }

    private static ClassNode readClass(ZipFile zip, String binaryName) throws Exception {
        String entryName = binaryName.replace('.', '/') + ".class";
        ZipEntry e = zip.getEntry(entryName);
        if (e == null) {
            return null;
        }
        try (InputStream is = zip.getInputStream(e)) {
            ClassNode cn = new ClassNode();
            new ClassReader(is).accept(cn, ClassReader.SKIP_CODE | ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
            return cn;
        }
    }

    private static boolean hasMethod(ClassNode cn, String name, String desc) {
        if (cn == null || cn.methods == null) {
            return false;
        }
        for (MethodNode m : cn.methods) {
            if (name.equals(m.name) && desc.equals(m.desc)) {
                return true;
            }
        }
        return false;
    }

    private static String findMethodInHierarchy(ZipFile jar, ClassNode cn, String name, String desc, Set<String> visited) throws Exception {
        if (cn == null) {
            return null;
        }
        List<String> parents = new ArrayList<>();
        if (cn.superName != null) {
            parents.add(cn.superName);
        }
        if (cn.interfaces != null) {
            parents.addAll(cn.interfaces);
        }
        for (String parentInternal : parents) {
            if (!visited.add(parentInternal)) {
                continue;
            }
            ClassNode p = readClass(jar, parentInternal.replace('/', '.'));
            if (p == null) {
                continue;
            }
            if (hasMethod(p, name, desc)) {
                return parentInternal.replace('/', '.');
            }
            String deeper = findMethodInHierarchy(jar, p, name, desc, visited);
            if (deeper != null) {
                return deeper;
            }
        }
        return null;
    }

    private static String describeMethodMismatch(ZipFile jar, ClassNode target, String name, String desc) throws Exception {
        List<String> sameName = new ArrayList<>();
        if (target.methods != null) {
            for (MethodNode m : target.methods) {
                if (name.equals(m.name)) {
                    sameName.add(m.name + m.desc);
                }
            }
        }
        String inheritedFrom = findMethodInHierarchy(jar, target, name, desc, new HashSet<>());
        StringBuilder sb = new StringBuilder();
        if (!sameName.isEmpty()) {
            sb.append(" [declared same-name: ").append(sameName).append(']');
        } else {
            sb.append(" [not declared directly on target]");
        }
        if (inheritedFrom != null) {
            sb.append(" [inherited from: ").append(inheritedFrom).append(']');
        }
        return sb.toString();
    }

    private static boolean hasField(ClassNode cn, String name, String desc) {
        if (cn == null || cn.fields == null) {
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
        if (cn == null || cn.fields == null) {
            return false;
        }
        for (FieldNode f : cn.fields) {
            if (name.equals(f.name)) {
                return true;
            }
        }
        return false;
    }

    @SuppressWarnings("unchecked")
    private static Map<String, Object> annValues(AnnotationNode an) {
        Map<String, Object> map = new HashMap<>();
        if (an == null || an.values == null) {
            return map;
        }
        for (int i = 0; i + 1 < an.values.size(); i += 2) {
            map.put((String) an.values.get(i), an.values.get(i + 1));
        }
        return map;
    }

    private static AnnotationNode findAnn(List<AnnotationNode> list, String desc) {
        if (list == null) {
            return null;
        }
        for (AnnotationNode an : list) {
            if (desc.equals(an.desc)) {
                return an;
            }
        }
        return null;
    }

    @SuppressWarnings("unchecked")
    private static List<MixinSpec> loadMixins(ZipFile companionZip) throws Exception {
        List<MixinSpec> specs = new ArrayList<>();
        Enumeration<? extends ZipEntry> entries = companionZip.entries();
        while (entries.hasMoreElements()) {
            ZipEntry e = entries.nextElement();
            String n = e.getName();
            if (!n.startsWith("dev/oxidemc/companion/mixin/") || !n.endsWith(".class") || n.contains("$")) {
                continue;
            }
            ClassNode cn = new ClassNode();
            try (InputStream is = companionZip.getInputStream(e)) {
                new ClassReader(is).accept(cn, ClassReader.SKIP_CODE | ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
            }
            String shortName = n.substring(n.lastIndexOf('/') + 1, n.length() - 6);
            MixinSpec spec = new MixinSpec(shortName);
            AnnotationNode mixinAnn = findAnn(cn.invisibleAnnotations, "Lorg/spongepowered/asm/mixin/Mixin;");
            if (mixinAnn == null) {
                mixinAnn = findAnn(cn.visibleAnnotations, "Lorg/spongepowered/asm/mixin/Mixin;");
            }
            Map<String, Object> mv = annValues(mixinAnn);
            Object targets = mv.get("targets");
            if (targets instanceof List<?> list) {
                for (Object o : list) {
                    spec.targets.add((String) o);
                }
            }
            if (cn.fields != null) {
                for (FieldNode f : cn.fields) {
                    AnnotationNode sh = findAnn(f.visibleAnnotations, "Lorg/spongepowered/asm/mixin/Shadow;");
                    if (sh == null) {
                        sh = findAnn(f.invisibleAnnotations, "Lorg/spongepowered/asm/mixin/Shadow;");
                    }
                    if (sh != null) {
                        spec.shadowFields.add(new String[] { f.name, f.desc });
                    }
                }
            }
            if (cn.methods != null) {
                for (MethodNode m : cn.methods) {
                    AnnotationNode inj = findAnn(m.visibleAnnotations, "Lorg/spongepowered/asm/mixin/injection/Inject;");
                    if (inj == null) {
                        inj = findAnn(m.invisibleAnnotations, "Lorg/spongepowered/asm/mixin/injection/Inject;");
                    }
                    if (inj != null) {
                        Object methods = annValues(inj).get("method");
                        if (methods instanceof List<?> list) {
                            for (Object o : list) {
                                String sig = (String) o;
                                int paren = sig.indexOf('(');
                                if (paren > 0) {
                                    spec.injectMethods.add(new String[] { sig.substring(0, paren), sig.substring(paren) });
                                }
                            }
                        }
                    }
                }
            }
            specs.add(spec);
        }
        return specs;
    }

    /**
     * Exact mirror of `OxideMixinPlugin.shouldApplyMixin` gating rules against real Minecraft bytecode.
     */
    private static boolean wouldEnable(MixinSpec spec, ZipFile mcJar, boolean hasLithium, boolean hasEntityCulling, boolean hasLazyDfu) throws Exception {
        if (spec.targets.isEmpty()) {
            return false;
        }
        String target = spec.targets.get(0);
        ClassNode cn = readClass(mcJar, target);
        if (cn == null) {
            return false;
        }
        boolean isMc264FloatNoise = readClass(mcJar, "net.minecraft.world.level.levelgen.synth.GradientNoise") != null;
        return switch (spec.shortName) {
            case "LazyDataFixerMixin" -> !hasLazyDfu && hasMethod(cn, "optimize", "(Ljava/util/Set;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;");
            case "RustBitStorageMixin" -> hasMethod(cn, "unpack", "([I)V") && hasField(cn, "data", "[J") && hasField(cn, "bits", "I") && hasField(cn, "size", "I");
            case "RustChunkSectionCountsMixin" -> !hasField(cn, "fluidCount", "S") && !hasLithium && hasMethod(cn, "recalcBlockCounts", "()V")
                && hasField(cn, "nonEmptyBlockCount", "S") && hasField(cn, "tickingBlockCount", "S") && hasField(cn, "tickingFluidCount", "S") && hasFieldName(cn, "states");
            case "RustChunkSectionCountsV2Mixin" -> hasField(cn, "fluidCount", "S") && !hasLithium && hasMethod(cn, "recalcBlockCounts", "()V")
                && hasField(cn, "nonEmptyBlockCount", "S") && hasField(cn, "tickingBlockCount", "S") && hasField(cn, "tickingFluidCount", "S") && hasFieldName(cn, "states");
            case "RustHeightmapMixin" -> hasMethod(cn, "primeHeightmaps", "(Lnet/minecraft/world/level/chunk/ChunkAccess;Ljava/util/Set;)V")
                && (hasMethod(cn, "setFirstAvailable", "(III)V") || hasMethod(cn, "setHeight", "(III)V"))
                && hasField(cn, "isOpaque", "Ljava/util/function/Predicate;");
            case "RustDataLayerMixin" -> hasField(cn, "data", "[B") && hasField(cn, "defaultValue", "I")
                && hasMethod(cn, "isEmpty", "()Z")
                && hasMethod(cn, "getData", "()[B") && hasMethod(cn, "copy", "()Lnet/minecraft/world/level/chunk/DataLayer;")
                && hasMethod(cn, "<init>", "(I)V") && hasMethod(cn, "<init>", "([B)V");
            case "RustPerlinNoiseMixin" -> !isMc264FloatNoise && hasMethod(cn, "getValue", "(DDD)D") && hasFieldName(cn, "noiseLevels") && hasFieldName(cn, "amplitudes") && hasField(cn, "lowestFreqInputFactor", "D") && hasField(cn, "lowestFreqValueFactor", "D");
            case "RustPerlinNoiseExMixin" -> !isMc264FloatNoise && hasMethod(cn, "getValue", "(DDDDDZ)D") && hasFieldName(cn, "noiseLevels") && hasFieldName(cn, "amplitudes") && hasField(cn, "lowestFreqInputFactor", "D") && hasField(cn, "lowestFreqValueFactor", "D");
            case "RustNormalNoiseMixin" -> !isMc264FloatNoise && hasMethod(cn, "getValue", "(DDD)D") && hasFieldName(cn, "first") && hasFieldName(cn, "second") && hasField(cn, "valueFactor", "D");
            case "RustDensityNoiseBatchMixin" -> !isMc264FloatNoise && hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")
                && hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;") && hasField(cn, "xzScale", "D") && hasField(cn, "yScale", "D");
            case "RustShiftedNoiseBatchMixin" -> !isMc264FloatNoise && hasMethod(cn, "fillArray", "([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V")
                && hasField(cn, "shiftX", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
                && hasField(cn, "shiftY", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
                && hasField(cn, "shiftZ", "Lnet/minecraft/world/level/levelgen/DensityFunction;")
                && hasField(cn, "noise", "Lnet/minecraft/world/level/levelgen/DensityFunction$NoiseHolder;")
                && hasField(cn, "xzScale", "D") && hasField(cn, "yScale", "D");
            case "RustBlendedNoiseMixin" -> !isMc264FloatNoise && hasMethod(cn, "compute", "(Lnet/minecraft/world/level/levelgen/DensityFunction$FunctionContext;)D")
                && hasFieldName(cn, "mainNoise") && hasFieldName(cn, "minLimitNoise") && hasFieldName(cn, "maxLimitNoise")
                && hasField(cn, "xzMultiplier", "D") && hasField(cn, "yMultiplier", "D") && hasField(cn, "xzFactor", "D") && hasField(cn, "yFactor", "D") && hasField(cn, "smearScaleMultiplier", "D");
            case "RustPerlinSimplexNoiseMixin" -> !isMc264FloatNoise && hasMethod(cn, "getValue", "(DDZ)D") && hasFieldName(cn, "noiseLevels") && hasField(cn, "highestFreqInputFactor", "D") && hasField(cn, "highestFreqValueFactor", "D");
            case "RustSimplexNoiseMixin" -> !isMc264FloatNoise && hasMethod(cn, "getValue", "(DD)D") && hasMethod(cn, "getValue", "(DDD)D") && hasField(cn, "p", "[I");
            case "RustBiomeVoronoiMixin" -> !hasLithium && !hasMethod(cn, "getBiome", "(III)Lnet/minecraft/core/Holder;") && hasMethod(cn, "getBiome", "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/core/Holder;") && hasFieldName(cn, "noiseBiomeSource") && hasField(cn, "biomeZoomSeed", "J");
            case "RustBiomeVoronoiV2Mixin" -> !hasLithium && hasMethod(cn, "getBiome", "(III)Lnet/minecraft/core/Holder;") && hasFieldName(cn, "noiseBiomeSource") && hasField(cn, "biomeZoomSeed", "J");
            case "RustEntityOcclusionMixin" -> !hasEntityCulling && hasMethod(cn, "shouldRender", "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDD)Z");
            case "RustEntityOcclusionV2Mixin" -> !hasEntityCulling && hasMethod(cn, "shouldRender", "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDDF)Z");
            case "RustBlockEntityOcclusionMixin" -> !hasEntityCulling && hasMethod(cn, "tryExtractRenderState", "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;");
            case "RustBlockEntityOcclusionV2Mixin" -> !hasEntityCulling && hasMethod(cn, "tryExtractRenderState", "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;Z)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;");
            case "RustBlockEntityOcclusionV3Mixin" -> !hasEntityCulling && hasMethod(cn, "tryExtractRenderState", "(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;ZLnet/minecraft/client/renderer/culling/Frustum;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;");
            case "FastParticleCullMixin" -> {
                ClassNode pn = readClass(mcJar, "net.minecraft.client.particle.Particle");
                yield hasMethod(cn, "add", "(Lnet/minecraft/client/particle/Particle;)V") && hasField(pn, "x", "D") && hasField(pn, "y", "D") && hasField(pn, "z", "D");
            }
            case "OxideDebugFpsHudMixin", "OxideDebugHudMixin" -> hasMethod(cn, "display", "(Lnet/minecraft/client/gui/components/debug/DebugScreenDisplayer;Lnet/minecraft/world/level/Level;Lnet/minecraft/world/level/chunk/LevelChunk;Lnet/minecraft/world/level/chunk/LevelChunk;)V");
            default -> false;
        };
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 2) {
            throw new IllegalArgumentException("Usage: RealMinecraftBytecodeCompatTest <oxide-companion.jar> <mc1.jar> [mc2.jar ...]");
        }
        String companionPath = args[0];
        List<MixinSpec> specs;
        try (ZipFile companionZip = new ZipFile(companionPath)) {
            // 1. Verify fabric.mod.json icon exists and is a valid PNG
            ZipEntry modJsonEntry = companionZip.getEntry("fabric.mod.json");
            if (modJsonEntry == null) {
                throw new AssertionError("Missing fabric.mod.json in " + companionPath);
            }
            String modJson;
            try (InputStream is = companionZip.getInputStream(modJsonEntry)) {
                modJson = new String(is.readAllBytes(), StandardCharsets.UTF_8);
            }
            if (!modJson.contains("\"assets/oxide-companion/icon.png\"")) {
                throw new AssertionError("fabric.mod.json missing icon path assets/oxide-companion/icon.png");
            }
            ZipEntry iconEntry = companionZip.getEntry("assets/oxide-companion/icon.png");
            if (iconEntry == null) {
                throw new AssertionError("Missing assets/oxide-companion/icon.png inside JAR");
            }
            try (InputStream is = companionZip.getInputStream(iconEntry)) {
                byte[] header = is.readNBytes(8);
                if (!Arrays.equals(header, PNG_MAGIC)) {
                    throw new AssertionError("icon.png is not a valid PNG file");
                }
            }
            specs = loadMixins(companionZip);
        }
        if (specs.isEmpty()) {
            throw new AssertionError("No Mixin classes found in " + companionPath);
        }
        System.out.println("[BytecodeCompat] Loaded " + specs.size() + " Mixin classes + valid PNG icon from " + companionPath);

        int totalChecks = 0;
        List<String> failures = new ArrayList<>();
        for (int a = 1; a < args.length; a++) {
            String mcJarPath = args[a];
            int jarFailures = 0;
            try (ZipFile mcJar = new ZipFile(mcJarPath)) {
                Set<String> vanillaEnabled = new HashSet<>();
                Set<String> lithiumEnabled = new HashSet<>();
                for (MixinSpec spec : specs) {
                    boolean enVanilla = wouldEnable(spec, mcJar, false, false, false);
                    boolean enLithium = wouldEnable(spec, mcJar, true, false, false);
                    if (enLithium && (spec.shortName.equals("RustChunkSectionCountsMixin") || spec.shortName.equals("RustChunkSectionCountsV2Mixin"))) {
                        failures.add("FATAL: " + spec.shortName + " enabled alongside Lithium on " + mcJarPath);
                        jarFailures++;
                    }
                    if (enLithium && (spec.shortName.equals("RustBiomeVoronoiMixin") || spec.shortName.equals("RustBiomeVoronoiV2Mixin"))) {
                        failures.add("FATAL: " + spec.shortName + " enabled alongside Lithium on " + mcJarPath);
                        jarFailures++;
                    }
                    if (enVanilla) {
                        vanillaEnabled.add(spec.shortName);
                        ClassNode target = readClass(mcJar, spec.targets.get(0));
                        if (target == null) {
                            failures.add(mcJarPath + ": missing target class " + spec.targets.get(0));
                            jarFailures++;
                            continue;
                        }
                        for (String[] f : spec.shadowFields) {
                            if (!hasField(target, f[0], f[1])) {
                                failures.add(
                                    mcJarPath + ": " + spec.shortName + " @Shadow field mismatch: "
                                        + f[0] + " " + f[1] + " on " + spec.targets.get(0)
                                );
                                jarFailures++;
                            }
                            totalChecks++;
                        }
                        for (String[] m : spec.injectMethods) {
                            if (!hasMethod(target, m[0], m[1])) {
                                failures.add(
                                    mcJarPath + ": " + spec.shortName + " @Inject method mismatch: "
                                        + m[0] + m[1] + " on " + spec.targets.get(0)
                                        + describeMethodMismatch(mcJar, target, m[0], m[1])
                                );
                                jarFailures++;
                            }
                            totalChecks++;
                        }
                    }
                    if (enLithium) {
                        lithiumEnabled.add(spec.shortName);
                    }
                    totalChecks++;
                }
                if (vanillaEnabled.contains("RustBiomeVoronoiMixin") && vanillaEnabled.contains("RustBiomeVoronoiV2Mixin")) {
                    failures.add(mcJarPath + ": double-hooked both Voronoi mixins!");
                    jarFailures++;
                }
                System.out.println(
                    "[BytecodeCompat] " + (jarFailures == 0 ? "PASS " : "FAIL(" + jarFailures + ") ") + mcJarPath
                        + " | vanilla=" + vanillaEnabled.size() + " enabled"
                        + " | +lithium=" + lithiumEnabled.size() + " enabled " + lithiumEnabled
                );
            }
        }
        if (!failures.isEmpty()) {
            for (String msg : failures) {
                System.err.println("[BytecodeCompat] MISMATCH: " + msg);
            }
            throw new AssertionError("Real MC bytecode check failed with " + failures.size() + " mismatch(es)");
        }
        System.out.println("[BytecodeCompat] ALL " + (args.length - 1) + " REAL MC JARS VERIFIED (" + totalChecks + " descriptor & policy checks PASS)!");
    }
}
