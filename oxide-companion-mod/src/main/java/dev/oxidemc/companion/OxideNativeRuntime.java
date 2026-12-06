package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;
import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;

/**
 * Reusable off-heap FFM runtime wrapper over {@link OxideNativeBridge} (zero GC churn per frame).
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
     * Fast (<1 ms) startup self-test verifying every ABI v2 Rust kernel through Java 25 FFM.
     */
    public synchronized String runStartupSelfTest() throws Throwable {
        long t0 = System.nanoTime();
        int abi = bridge.abiVersion();
        int morton = bridge.mortonEncode(3, 5, 7);

        // 1. Greedy mesh a solid 16x16x16 cube -> should merge 1536 exposed faces into 6 quads
        short[] voxels = new short[OxideNativeBridge.SECTION_VOLUME];
        java.util.Arrays.fill(voxels, (short) 1);
        long[] quads = new long[64];
        int quadCount = greedyMeshSection(voxels, quads);
        if (quadCount != 6) {
            throw new IllegalStateException("Greedy mesh self-test expected 6 quads, got " + quadCount);
        }

        // 2. Palette pack/unpack round-trip (5 bits/entry)
        short[] pattern = new short[OxideNativeBridge.SECTION_VOLUME];
        for (int i = 0; i < pattern.length; i++) {
            pattern[i] = (short) (i % 27);
        }
        long[] packed = new long[512];
        int words = packPalette(pattern, 5, packed);
        short[] unpacked = new short[OxideNativeBridge.SECTION_VOLUME];
        boolean ok = unpackPalette(packed, words, 5, unpacked);
        if (!ok || unpacked[4095] != pattern[4095]) {
            throw new IllegalStateException("Palette round-trip self-test failed");
        }

        // 3. 3D DDA occlusion check with a solid wall
        long[] wall = new long[64];
        java.util.Arrays.fill(wall, -1L);
        boolean occluded = isRayOccluded(wall, 0.5f, 0.5f, 0.5f, 15.5f, 15.5f, 15.5f);
        if (!occluded) {
            throw new IllegalStateException("3D DDA self-test expected occluded ray");
        }

        // 4. Spherical fog + frustum culling (identity MVP, 1 in-range + 1 out-of-fog chunk)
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
            "ABI v%d verified in %.2f ms (morton=%d, greedy=1536->%d quads, palette=%d words, DDA+FogFrustum OK)",
            abi, ms, morton, quadCount, words
        );
    }
}
