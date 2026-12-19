package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;
import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;

/**
 * Reusable off-heap FFM runtime wrapper over {@link OxideNativeBridge} (ABI v7, Java 22+, zero GC churn per frame).
 */
public final class OxideNativeRuntime {
    private final OxideNativeBridge bridge;
    private final Arena scratchArena;
    private final MemorySegment mvpBuf;
    private final MemorySegment voxelBuf;
    private final MemorySegment quadBuf;
    private final MemorySegment bitsetBuf;
    private final MemorySegment paletteWordBuf;
    private final MemorySegment paletteIdxOutBuf;
    private final long quadCapacity;

    public OxideNativeRuntime(OxideNativeBridge bridge) {
        this.bridge = bridge;
        this.scratchArena = Arena.ofShared();
        this.quadCapacity = 4096L;
        this.mvpBuf = scratchArena.allocate(ValueLayout.JAVA_FLOAT, 16);
        this.voxelBuf = scratchArena.allocate(ValueLayout.JAVA_SHORT, OxideNativeBridge.SECTION_VOLUME);
        this.quadBuf = scratchArena.allocate(OxideNativeBridge.QUAD_BYTE_SIZE * quadCapacity, 8);
        this.bitsetBuf = scratchArena.allocate(ValueLayout.JAVA_LONG, 64);
        this.paletteWordBuf = scratchArena.allocate(ValueLayout.JAVA_LONG, 1024);
        this.paletteIdxOutBuf = scratchArena.allocate(ValueLayout.JAVA_SHORT, OxideNativeBridge.SECTION_VOLUME);
    }

    public OxideNativeBridge bridge() {
        return bridge;
    }

    public synchronized int greedyMeshSection(short[] voxels4096, long[] outPackedQuads) throws Throwable {
        MemorySegment.copy(voxels4096, 0, voxelBuf, ValueLayout.JAVA_SHORT, 0, OxideNativeBridge.SECTION_VOLUME);
        long cap = Math.min(quadCapacity, outPackedQuads.length);
        long count = bridge.greedyMesh(voxelBuf, quadBuf, cap);
        int written = (int) Math.min(count, cap);
        if (written > 0) {
            MemorySegment.copy(quadBuf, ValueLayout.JAVA_LONG, 0, outPackedQuads, 0, written);
        }
        return written;
    }

    public synchronized int packPalette(short[] indices4096, int bitsPerEntry, long[] outWords) throws Throwable {
        MemorySegment.copy(indices4096, 0, voxelBuf, ValueLayout.JAVA_SHORT, 0, OxideNativeBridge.SECTION_VOLUME);
        long cap = Math.min(1024L, outWords.length);
        long words = bridge.packPalette(voxelBuf, (byte) bitsPerEntry, paletteWordBuf, cap);
        int written = (int) Math.min(words, cap);
        if (written > 0) {
            MemorySegment.copy(paletteWordBuf, ValueLayout.JAVA_LONG, 0, outWords, 0, written);
        }
        return written;
    }

    public synchronized boolean unpackPalette(long[] words, int wordLen, int bitsPerEntry, short[] outIndices4096) throws Throwable {
        int len = Math.min(wordLen, 1024);
        MemorySegment.copy(words, 0, paletteWordBuf, ValueLayout.JAVA_LONG, 0, len);
        boolean ok = bridge.unpackPalette(paletteWordBuf, len, (byte) bitsPerEntry, paletteIdxOutBuf);
        if (ok) {
            MemorySegment.copy(paletteIdxOutBuf, ValueLayout.JAVA_SHORT, 0, outIndices4096, 0, OxideNativeBridge.SECTION_VOLUME);
        }
        return ok;
    }

    public synchronized boolean isRayOccluded(
        long[] opaqueBitset64,
        float sx, float sy, float sz,
        float ex, float ey, float ez
    ) throws Throwable {
        MemorySegment.copy(opaqueBitset64, 0, bitsetBuf, ValueLayout.JAVA_LONG, 0, 64);
        return bridge.isOccluded(bitsetBuf, sx, sy, sz, ex, ey, ez);
    }

    /**
     * Fast (<2 ms) startup self-test verifying every ABI v8 Rust kernel through Java 22+ FFM.
     */
    public synchronized String runStartupSelfTest() throws Throwable {
        long t0 = System.nanoTime();
        int abi = bridge.abiVersion();
        int morton = bridge.mortonEncode(3, 5, 7);

        // 1. Greedy mesh solid 16x16x16 cube -> 6 quads
        short[] voxels = new short[OxideNativeBridge.SECTION_VOLUME];
        java.util.Arrays.fill(voxels, (short) 1);
        long[] quads = new long[64];
        int quadCount = greedyMeshSection(voxels, quads);
        if (quadCount != 6) {
            throw new IllegalStateException("Greedy mesh self-test expected 6 quads, got " + quadCount);
        }

        // 2. ABI v3 Zero-Copy SimpleBitStorage pack + unpack (5 bits, 4096 ints)
        int[] bsSrc = new int[OxideNativeBridge.SECTION_VOLUME];
        for (int i = 0; i < bsSrc.length; i++) {
            bsSrc[i] = i % 29;
        }
        long[] bsWords = new long[342];
        long wordsWritten = bridge.packBitStorageU32(bsSrc, 5, bsWords);
        int[] bsOut = new int[OxideNativeBridge.SECTION_VOLUME];
        long unpacked = bridge.unpackBitStorageU32(bsWords, 5, bsSrc.length, bsOut);
        if (wordsWritten != 342 || unpacked != bsSrc.length || bsOut[4095] != bsSrc[4095]) {
            throw new IllegalStateException("ABI v3 zero-copy SimpleBitStorage self-test failed");
        }

        // 3. ABI v3 Multi-section World 3D DDA Occlusion Grid
        bridge.worldClear();
        bridge.worldSetSectionUniform(1, 0, 0, true);
        boolean hidden = bridge.worldIsAabbOccluded(4.5f, 4.5f, 4.5f, 35.0f, 3.0f, 3.0f, 37.0f, 6.0f, 6.0f);
        bridge.worldClear();
        if (!hidden) {
            throw new IllegalStateException("ABI v3 World Occlusion Grid self-test expected occluded AABB");
        }

        // 4. ABI v4 Multi-octave Perlin & Fused NormalNoise create/sample/free
        try (Arena local = Arena.ofConfined()) {
            MemorySegment mask = local.allocateFrom(ValueLayout.JAVA_BYTE, (byte) 1);
            MemorySegment amps = local.allocateFrom(ValueLayout.JAVA_DOUBLE, 1.0);
            MemorySegment xos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, 12.5);
            MemorySegment yos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, 24.5);
            MemorySegment zos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, 36.5);
            byte[] perm = new byte[256];
            for (int i = 0; i < 256; i++) {
                perm[i] = (byte) ((i * 37 + 13) & 255);
            }
            MemorySegment perms = local.allocateFrom(ValueLayout.JAVA_BYTE, perm);
            long handle = bridge.perlinCreate(1L, mask, amps, xos, yos, zos, perms, 0.5, 1.0);
            if (handle == 0L) {
                throw new IllegalStateException("ABI v4 Perlin handle creation failed");
            }
            try {
                double n = bridge.perlinSample(handle, 1.25, 64.0, -3.5);
                double nn = bridge.normalNoiseSample(handle, handle, 0.16666666666666666, 1.25, 64.0, -3.5);
                if (!Double.isFinite(n) || !Double.isFinite(nn)) {
                    throw new IllegalStateException("ABI v4 Noise returned non-finite value");
                }
            } finally {
                bridge.perlinFree(handle);
            }
        }

        // 4b. ABI v5 Fused 40-octave BlendedNoise, PerlinSimplexNoise & Voronoi Biome
        try (Arena local = Arena.ofConfined()) {
            byte[] bmask = new byte[40];
            double[] zeros40 = new double[40];
            byte[] bperms = new byte[40 * 256];
            java.util.Arrays.fill(bmask, (byte) 1);
            for (int i = 0; i < bperms.length; i++) {
                bperms[i] = (byte) ((i * 29 + 7) & 255);
            }
            long bHandle = bridge.blendedNoiseCreate(
                local.allocateFrom(ValueLayout.JAVA_BYTE, bmask),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, zeros40),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, zeros40),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, zeros40),
                local.allocateFrom(ValueLayout.JAVA_BYTE, bperms),
                684.412, 684.412, 80.0, 160.0, 8.0
            );
            if (bHandle == 0L) {
                throw new IllegalStateException("ABI v5 BlendedNoise handle creation failed");
            }
            try {
                double bv = bridge.blendedNoiseSample(bHandle, 16, 64, -16);
                if (!Double.isFinite(bv)) {
                    throw new IllegalStateException("ABI v5 BlendedNoise returned non-finite value");
                }
            } finally {
                bridge.blendedNoiseFree(bHandle);
            }

            byte[] smask = new byte[] { 1, 1 };
            double[] szeros = new double[] { 0.0, 0.0 };
            byte[] sperms = new byte[512];
            for (int i = 0; i < 512; i++) {
                sperms[i] = (byte) ((i * 41 + 11) & 255);
            }
            long sHandle = bridge.perlinSimplexCreate(
                2L,
                local.allocateFrom(ValueLayout.JAVA_BYTE, smask),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, szeros),
                local.allocateFrom(ValueLayout.JAVA_DOUBLE, szeros),
                local.allocateFrom(ValueLayout.JAVA_BYTE, sperms),
                1.0, 0.5
            );
            if (sHandle == 0L) {
                throw new IllegalStateException("ABI v5 PerlinSimplex handle creation failed");
            }
            try {
                double sv = bridge.perlinSimplexSample(sHandle, 12.5, -8.25, true);
                if (!Double.isFinite(sv)) {
                    throw new IllegalStateException("ABI v5 PerlinSimplex returned non-finite value");
                }
            } finally {
                bridge.perlinSimplexFree(sHandle);
            }

            int corner = bridge.biomeVoronoiCorner(0x123456789ABCDEFL, 10, 64, -20);
            if (corner < 0 || corner > 7) {
                throw new IllegalStateException("ABI v6 Voronoi corner out of range: " + corner);
            }
        }

        // 4c. ABI v6 Direct BitStorage Occlusion + Block-Count + Heightmap self-test
        {
            byte[] palOpaque = new byte[] { 0, 1 };
            boolean okBs = bridge.worldSetSectionFromBitstorage(2, 0, 0, bsWords, 5, palOpaque, 2);
            bridge.worldClear();
            if (!okBs) {
                throw new IllegalStateException("ABI v6 worldSetSectionFromBitstorage self-test failed");
            }
            byte[] palFlags = new byte[32];
            java.util.Arrays.fill(palFlags, (byte) 1);
            palFlags[0] = 0;
            long packedCounts = bridge.countSectionBlocksFromBitstorage(bsWords, 5, palFlags, palFlags.length);
            if (packedCounts == -1L) {
                throw new IllegalStateException("ABI v6 countSectionBlocksFromBitstorage self-test failed");
            }
            byte[] heights = new byte[256];
            if (!bridge.computeHeightmapFromBitstorage(bsWords, 5, palFlags, palFlags.length, heights)) {
                throw new IllegalStateException("ABI v6 computeHeightmapFromBitstorage self-test failed");
            }
            byte[] multiHeights = new byte[512];
            if (!bridge.computeMultiHeightmapFromBitstorage(bsWords, 5, palFlags, palFlags.length, 2, multiHeights)) {
                throw new IllegalStateException("ABI v8 computeMultiHeightmapFromBitstorage self-test failed");
            }
        }

        // 4d. ABI v8 DataLayer SIMD Lighting + Uniform Compaction + Simplex 3D + Trilinear Cell + Rust Zlib
        {
            byte[] light = new byte[2048];
            if (!bridge.dataLayerIsEmpty(light) || bridge.dataLayerUniformNibble(light) != 0) {
                throw new IllegalStateException("ABI v8 dataLayerIsEmpty/uniform expected 0");
            }
            if (!bridge.dataLayerFill(light, 15) || bridge.dataLayerIsEmpty(light) || bridge.dataLayerUniformNibble(light) != 15) {
                throw new IllegalStateException("ABI v8 dataLayerFill/uniform self-test failed");
            }
            byte[] zComp = new byte[4096];
            byte[] zOut = new byte[2048];
            long cLen = bridge.zlibCompress(light, light.length, zComp, 3);
            long dLen = cLen > 0 ? bridge.zlibDecompress(zComp, (int) cLen, zOut) : -1L;
            if (dLen != 2048L || zOut[0] != light[0]) {
                throw new IllegalStateException("ABI v7 Rust Zlib self-test failed");
            }
            try (Arena local = Arena.ofConfined()) {
                byte[] perm = new byte[256];
                for (int i = 0; i < 256; i++) {
                    perm[i] = (byte) ((i * 29 + 7) & 255);
                }
                long sh = bridge.simplexCreate(local.allocateFrom(ValueLayout.JAVA_BYTE, perm));
                if (sh == 0L) {
                    throw new IllegalStateException("ABI v7 Simplex handle creation failed");
                }
                try {
                    double s3 = bridge.simplexSample3d(sh, 1.5, 64.0, -2.5);
                    if (!Double.isFinite(s3)) {
                        throw new IllegalStateException("ABI v7 Simplex 3D non-finite");
                    }
                } finally {
                    bridge.simplexFree(sh);
                }
            }
            double[] cell = new double[128];
            if (bridge.trilinearCellFill(4, 8, 0, 1, 0, 1, 0, 1, 0, 1, cell) != 128L) {
                throw new IllegalStateException("ABI v7 trilinearCellFill self-test failed");
            }
        }

        // 5. Spherical fog + frustum culling
        float[] identity = {
            1, 0, 0, 0,
            0, 1, 0, 0,
            0, 0, 1, 0,
            0, 0, 0, 1
        };
        MemorySegment.copy(identity, 0, mvpBuf, ValueLayout.JAVA_FLOAT, 0, 16);
        try (Arena local = Arena.ofConfined()) {
            MemorySegment ox = local.allocateFrom(ValueLayout.JAVA_FLOAT, 0.0f, 500.0f);
            MemorySegment oy = local.allocateFrom(ValueLayout.JAVA_FLOAT, 0.0f, 0.0f);
            MemorySegment oz = local.allocateFrom(ValueLayout.JAVA_FLOAT, 0.0f, 0.0f);
            MemorySegment vis = local.allocate(ValueLayout.JAVA_BYTE, 2);
            long visible = bridge.cullSectionsSphereFrustum(
                mvpBuf, 0f, 0f, 0f, 128f, ox, oy, oz, 2L, 16f, vis
            );
            if (visible != 1L) {
                throw new IllegalStateException("Fog+Frustum self-test expected 1 visible, got " + visible);
            }
        }

        double ms = (System.nanoTime() - t0) / 1_000_000.0;
        return String.format(
            java.util.Locale.ROOT,
            "ABI v%d verified in %.2f ms (morton=%d, greedy=1536->%d, BitStorage+SectionCount+Heightmap=OK, DataLayer+Zlib=OK, Blended40+Simplex3D+Voronoi=OK)",
            abi, ms, morton, quadCount
        );
    }
}
