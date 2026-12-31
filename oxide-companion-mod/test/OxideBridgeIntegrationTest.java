import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideBiomeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMixinPlugin;
import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;
import java.util.Arrays;
import net.minecraft.core.Holder;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.levelgen.DensityFunction;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import org.spongepowered.asm.service.IClassBytecodeProvider;
import org.spongepowered.asm.service.IMixinService;

/**
 * End-to-end Java 22+ Project Panama FFM ABI v8 integration test against live `liboxidemc_native`.
 * Invoked by `sh oxide-companion-mod/build.sh --test <lib_path>` and GitHub Actions CI.
 */
public final class OxideBridgeIntegrationTest {
    private static void check(boolean cond, String msg) {
        if (!cond) {
            throw new AssertionError("FAILED: " + msg);
        }
    }

    private interface LegacyBiomeResolver {
        Holder<Biome> getNoiseBiome(int x, int y, int z);
    }

    private static final class MockManagerLegacy {
        private final LegacyBiomeResolver noiseBiomeSource;

        MockManagerLegacy(LegacyBiomeResolver src) {
            this.noiseBiomeSource = src;
        }
    }

    private static final class MockManagerModern {
        private final NoiseBiomeResolver noiseBiomeSource;

        MockManagerModern(NoiseBiomeResolver src) {
            this.noiseBiomeSource = src;
        }
    }

    public static void main(String[] args) throws Throwable {
        if (args.length < 1 || args[0].isBlank()) {
            throw new IllegalArgumentException("Usage: OxideBridgeIntegrationTest <path-to-liboxidemc_native>");
        }
        System.setProperty("oxidemc.native.lib", args[0]);

        // 1. Concurrent thread-safe init check (guards against early worker race)
        Thread[] initThreads = new Thread[4];
        OxideNativeBridge[] seen = new OxideNativeBridge[4];
        for (int i = 0; i < initThreads.length; i++) {
            final int idx = i;
            initThreads[i] = new Thread(() -> seen[idx] = OxideCompanionMod.bridgeOrInit());
            initThreads[i].start();
        }
        for (Thread t : initThreads) {
            t.join();
        }
        for (int i = 0; i < seen.length; i++) {
            check(seen[i] != null, "concurrent bridgeOrInit returned null on thread " + i);
        }
        check(OxideCompanionMod.isFastReady(), "OxideFastHandles.READY must be true");

        OxideNativeBridge bridge = seen[0];
        check(bridge.abiVersion() == 8, "expected ABI v8, got " + bridge.abiVersion());

        // 2. SimpleBitStorage pack/unpack roundtrip via C2 FastHandles
        int[] src = new int[4096];
        for (int i = 0; i < src.length; i++) {
            src[i] = (i * 13 + 5) & 31;
        }
        long[] words = new long[342];
        check(bridge.packBitStorageU32(src, 5, words) == 342L, "packBitStorageU32 word count");
        int[] unpacked = new int[4096];
        check(OxideFastHandles.unpackBitStorageU32(words, 5, 4096, unpacked) == 4096L, "unpackBitStorageU32 count");
        check(Arrays.equals(src, unpacked), "SimpleBitStorage roundtrip mismatch");

        // 3. Single-pass multi-heightmap BitStorage scan (ABI v8)
        int[] hVoxels = new int[4096];
        for (int y = 0; y < 4; y++) {
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    hVoxels[(y << 8) | (z << 4) | x] = 1; // solid stone
                }
            }
        }
        hVoxels[(7 << 8) | (9 << 4) | 5] = 2; // ticking solid
        hVoxels[(11 << 8) | (3 << 4) | 2] = 3; // fluid only
        long[] hWords = new long[256];
        check(bridge.packBitStorageU32(hVoxels, 4, hWords) == 256L, "heightmap voxel pack");
        byte[] palBitmasks = new byte[] { 0b00, 0b11, 0b11, 0b10 };
        byte[] multiOut = new byte[2 * 256];
        check(
            OxideFastHandles.computeMultiHeightmapFromBitstorage(hWords, 4, palBitmasks, 4, 2, multiOut),
            "computeMultiHeightmapFromBitstorage failed"
        );
        check((multiOut[(9 << 4) | 5] & 0xFF) == 8, "map 0 col (5,9) expected 8");
        check((multiOut[(3 << 4) | 2] & 0xFF) == 4, "map 0 col (2,3) expected 4");
        check((multiOut[256 + ((3 << 4) | 2)] & 0xFF) == 12, "map 1 col (2,3) expected 12");

        // 3b. Direct BitStorage section block + fluid counting (MC 26.1-26.3 legacy + MC 26.4+ fluidCount)
        byte[] secPalFlags = new byte[] {
            0,      // 0: air
            1,      // 1: solid stone (nonEmpty)
            1 | 2,  // 2: ticking solid
            1 | 8 | 4 // 3: waterlogged/fluid ticking (nonEmpty + fluid + tickingFluid)
        };
        long secPacked = OxideFastHandles.countSectionBlocksFromBitstorage(hWords, 4, secPalFlags, 4);
        check(secPacked != -1L, "countSectionBlocksFromBitstorage failed");
        int legacyNonEmpty = (int) (secPacked & 0xFFFFL);
        int tickBlk = (int) ((secPacked >>> 16) & 0xFFFFL);
        int tickFld = (int) ((secPacked >>> 32) & 0xFFFFL);
        int fluidCnt = (int) ((secPacked >>> 48) & 0xFFFFL);
        check(legacyNonEmpty == (4 * 256 + 3), "legacy nonEmpty expected 1027, got " + legacyNonEmpty);
        check(fluidCnt == 1, "MC 26.4+ fluidCount expected 1, got " + fluidCnt);
        check((legacyNonEmpty - fluidCnt) == (4 * 256 + 2), "MC 26.4+ pure nonEmpty expected 1026");
        check(tickBlk == 1 && tickFld == 1, "ticking counts expected (1, 1)");

        // 4. DataLayer SIMD fill, copy & uniform compaction (ABI v8)
        byte[] layer = new byte[2048];
        check(OxideFastHandles.dataLayerIsEmpty(layer), "fresh layer must be empty");
        check(OxideFastHandles.dataLayerUniformNibble(layer) == 0, "fresh layer uniform nibble 0");
        check(OxideFastHandles.dataLayerFill(layer, 11), "dataLayerFill 11");
        check(OxideFastHandles.dataLayerUniformNibble(layer) == 11, "filled layer uniform nibble 11");
        layer[500] = 0x3B;
        check(OxideFastHandles.dataLayerUniformNibble(layer) == -1, "mixed layer uniform nibble -1");
        byte[] layerCopy = new byte[2048];
        check(OxideFastHandles.dataLayerCopy(layer, layerCopy), "dataLayerCopy");
        check(Arrays.equals(layer, layerCopy), "dataLayerCopy byte equality");

        // 5. NormalNoise batch vs single bit-for-bit parity (ABI v8 DensityFunctions$Noise path)
        try (Arena local = Arena.ofConfined()) {
            byte[] mask = new byte[] { 1, 1, 1 };
            double[] amps = new double[] { 1.0, 0.5, 0.25 };
            double[] xos = new double[] { 1.25, 2.5, 3.75 };
            double[] yos = new double[] { 4.25, 5.5, 6.75 };
            double[] zos = new double[] { 7.25, 8.5, 9.75 };
            byte[] perms = new byte[3 * 256];
            for (int i = 0; i < perms.length; i++) {
                perms[i] = (byte) ((i * 31 + 17) & 255);
            }
            long h1 = bridge.perlinCreate(
                3L,
                local.allocateFrom(ValueLayout.JAVA_BYTE, mask),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, amps),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, xos),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, yos),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, zos),
                local.allocateFrom(ValueLayout.JAVA_BYTE, perms),
                0.25, 1.0
            );
            check(h1 != 0L, "perlinCreate handle");
            try {
                double[] xs = new double[] { 1.1, 2.2, 3.3, 4.4, 5.5, 6.6 };
                double[] ys = new double[] { 64.0, 65.0, 66.0, 67.0, 68.0, 69.0 };
                double[] zs = new double[] { -1.5, -2.5, -3.5, -4.5, -5.5, -6.5 };
                double[] batchOut = new double[xs.length];
                double vf = 0.16666666666666666;
                long n = OxideFastHandles.normalNoiseSampleBatch(h1, h1, vf, xs, ys, zs, xs.length, batchOut);
                check(n == xs.length, "normalNoiseSampleBatch count");
                for (int i = 0; i < xs.length; i++) {
                    double single = OxideFastHandles.normalNoiseSample(h1, h1, vf, xs[i], ys[i], zs[i]);
                    check(
                        Double.doubleToRawLongBits(single) == Double.doubleToRawLongBits(batchOut[i]),
                        "NormalNoise batch/single bit mismatch at " + i
                    );
                }
            } finally {
                bridge.perlinFree(h1);
            }
        }

        // 6. WorldOcclusionGrid direct BitStorage upload + 3D DDA AABB & Point culling
        bridge.worldClear();
        byte[] solidPal = new byte[] { 0, 1 };
        int[] solidSec = new int[4096];
        Arrays.fill(solidSec, 1);
        long[] solidWords = new long[256];
        bridge.packBitStorageU32(solidSec, 4, solidWords);
        check(
            OxideFastHandles.worldSetSectionFromBitstorage(1, 0, 0, solidWords, 4, solidPal, 2),
            "worldSetSectionFromBitstorage"
        );
        check(
            OxideFastHandles.worldIsAabbOccluded(4f, 4f, 4f, 35f, 3f, 3f, 37f, 6f, 6f),
            "worldIsAabbOccluded expected true behind solid wall"
        );
        check(
            OxideFastHandles.worldIsPointOccluded(4f, 4f, 4f, 36f, 4f, 4f),
            "worldIsPointOccluded expected true behind solid wall"
        );
        bridge.worldClear();

        // 7. Voronoi Biome corner + Zlib roundtrip
        int corner = OxideFastHandles.biomeVoronoiCorner(0x123456789ABCDEFL, 100, 64, -200);
        check(corner >= 0 && corner <= 7, "biomeVoronoiCorner range");

        byte[] comp = new byte[4096];
        byte[] decomp = new byte[2048];
        long cLen = bridge.zlibCompress(layer, layer.length, comp, 4);
        check(cLen > 0, "zlibCompress");
        long dLen = bridge.zlibDecompress(comp, (int) cLen, decomp);
        check(dLen == 2048L && Arrays.equals(layer, decomp), "zlibDecompress parity");

        // 8. Mixin & Sponge Service ABI regression guard (catches stub signature bugs like IBytecodeProvider)
        check(
            IMixinService.class.getMethod("getBytecodeProvider").getReturnType() == IClassBytecodeProvider.class,
            "IMixinService.getBytecodeProvider() must return IClassBytecodeProvider"
        );
        check(
            IClassBytecodeProvider.class.getMethod("getClassNode", String.class, boolean.class) != null,
            "IClassBytecodeProvider.getClassNode(String, boolean) missing"
        );
        check(
            DensityFunction.NoiseHolder.class.getMethod("noise").getReturnType() == NormalNoise.class,
            "DensityFunction.NoiseHolder.noise() must return NormalNoise"
        );
        OxideMixinPlugin plugin = new OxideMixinPlugin();
        plugin.onLoad("dev.oxidemc.companion.mixin");
        check(plugin.getRefMapperConfig() == null, "plugin refmap must be null");

        // 9. Version-independent BiomeManager.noiseBiomeSource bridge check (MC 26.1-26.4+)
        Holder<Biome> sentinelA = new Holder<>() {};
        Holder<Biome> sentinelB = new Holder<>() {};
        MockManagerLegacy mgrLegacy = new MockManagerLegacy((x, y, z) -> (x == 1 && y == 2 && z == 3) ? sentinelA : null);
        MockManagerModern mgrModern = new MockManagerModern((x, y, z) -> (x == -4 && y == 5 && z == -6) ? sentinelB : null);
        check(OxideBiomeBridge.getNoiseBiome(mgrLegacy, 1, 2, 3) == sentinelA, "OxideBiomeBridge legacy resolver mismatch");
        check(OxideBiomeBridge.getNoiseBiome(mgrModern, -4, 5, -6) == sentinelB, "OxideBiomeBridge modern resolver mismatch");
        OxideBiomeBridge.BoundSource boundLegacy = OxideBiomeBridge.bind(mgrLegacy);
        OxideBiomeBridge.BoundSource boundModern = OxideBiomeBridge.bind(mgrModern);
        check(boundLegacy != null && OxideBiomeBridge.getNoiseBiome(boundLegacy, 1, 2, 3) == sentinelA, "OxideBiomeBridge bind legacy mismatch");
        check(boundModern != null && OxideBiomeBridge.getNoiseBiome(boundModern, -4, 5, -6) == sentinelB, "OxideBiomeBridge bind modern mismatch");

        System.out.println("[OxideBridgeTest] PASS: all ABI v8 Java<->Rust FFM kernels, BiomeBridge & Mixin ABI guards verified!");

        if (args.length >= 2 && "--stress".equals(args[1])) {
            final int threads = 4;
            final int itersPerThread = 250_000; // 1,000,000 live FFM crossings total
            final byte[] stressLayer = new byte[2048];
            Arrays.fill(stressLayer, (byte) 0x77);
            final long[] stressWords = words.clone();
            final int[] stressSrc = src.clone();
            final byte[] stressPalFlags = secPalFlags.clone();
            final byte[] stressHmMasks = palBitmasks.clone();
            final long[] stressHWords = hWords.clone();
            final Holder<Biome> stressSentinel = new Holder<>() {};
            final MockManagerModern stressMgr = new MockManagerModern((x, y, z) -> stressSentinel);

            bridge.worldClear();
            bridge.worldSetSectionUniform(1, 0, 0, true);

            Thread[] workers = new Thread[threads];
            Throwable[] errors = new Throwable[threads];
            long t0 = System.nanoTime();
            for (int t = 0; t < threads; t++) {
                final int tid = t;
                workers[t] = new Thread(() -> {
                    try {
                        int[] localOut = new int[4096];
                        byte[] localMulti = new byte[2 * 256];
                        for (int i = 0; i < itersPerThread; i++) {
                            int op = i & 7;
                            int x = (tid * 10007 + i * 13) - 20_000;
                            int y = (i & 255) - 64;
                            int z = (tid * 31337 - i * 17) + 10_000;
                            switch (op) {
                                case 0 -> {
                                    int c = OxideFastHandles.biomeVoronoiCorner(0xDEADBEEFCAFEBABEL ^ tid, x, y, z);
                                    if (c < 0 || c > 7) {
                                        throw new AssertionError("voronoi corner out of range: " + c);
                                    }
                                }
                                case 1 -> {
                                    if (OxideFastHandles.dataLayerUniformNibble(stressLayer) != 7) {
                                        throw new AssertionError("dataLayerUniformNibble mismatch");
                                    }
                                }
                                case 2 -> {
                                    long p = OxideFastHandles.countSectionBlocksFromBitstorage(stressHWords, 4, stressPalFlags, 4);
                                    if ((int) (p & 0xFFFFL) != (4 * 256 + 3) || (int) ((p >>> 48) & 0xFFFFL) != 1) {
                                        throw new AssertionError("countSectionBlocks mismatch: " + p);
                                    }
                                }
                                case 3 -> {
                                    if (!OxideFastHandles.worldIsAabbOccluded(4f, 4f, 4f, 35f, 3f, 3f, 37f, 6f, 6f)) {
                                        throw new AssertionError("worldIsAabbOccluded expected true");
                                    }
                                }
                                case 4 -> {
                                    if (OxideBiomeBridge.getNoiseBiome(stressMgr, x, y, z) != stressSentinel) {
                                        throw new AssertionError("OxideBiomeBridge sentinel mismatch");
                                    }
                                }
                                case 5 -> {
                                    if ((i & 127) == 5) {
                                        long n = OxideFastHandles.unpackBitStorageU32(stressWords, 5, 4096, localOut);
                                        if (n != 4096L || localOut[0] != stressSrc[0] || localOut[4095] != stressSrc[4095]) {
                                            throw new AssertionError("unpackBitStorageU32 stress mismatch");
                                        }
                                    } else {
                                        int c = OxideFastHandles.biomeVoronoiCorner(0x123456789ABCDEFL, x, y, z);
                                        if (c < 0 || c > 7) {
                                            throw new AssertionError("voronoi range");
                                        }
                                    }
                                }
                                case 6 -> {
                                    if ((i & 127) == 6) {
                                        if (!OxideFastHandles.computeMultiHeightmapFromBitstorage(stressHWords, 4, stressHmMasks, 4, 2, localMulti)
                                            || (localMulti[256 + ((3 << 4) | 2)] & 0xFF) != 12) {
                                            throw new AssertionError("computeMultiHeightmap stress mismatch");
                                        }
                                    } else {
                                        if (OxideFastHandles.dataLayerUniformNibble(stressLayer) != 7) {
                                            throw new AssertionError("dataLayerUniformNibble mismatch");
                                        }
                                    }
                                }
                                default -> {
                                    if (!OxideFastHandles.worldIsPointOccluded(4f, 4f, 4f, 36f, 4f, 4f)) {
                                        throw new AssertionError("worldIsPointOccluded expected true");
                                    }
                                }
                            }
                        }
                    } catch (Throwable ex) {
                        errors[tid] = ex;
                    }
                });
                workers[t].start();
            }
            for (Thread w : workers) {
                w.join();
            }
            bridge.worldClear();
            for (int t = 0; t < threads; t++) {
                if (errors[t] != null) {
                    throw new AssertionError("Stress thread " + t + " failed", errors[t]);
                }
            }
            double ms = (System.nanoTime() - t0) / 1_000_000.0;
            System.out.printf(
                java.util.Locale.ROOT,
                "[OxideBridgeTest] STRESS PASS: %d concurrent Java<->Rust FFM ops across %d threads in %.1f ms!%n",
                threads * itersPerThread, threads, ms
            );
        }
    }
}
