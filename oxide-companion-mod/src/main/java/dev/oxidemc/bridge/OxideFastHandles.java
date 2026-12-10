package dev.oxidemc.bridge;

import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;

/**
 * HotSpot C2 Constant-Folded (`static final MethodHandle`) FFM Dispatch Table (ABI v8).
 *
 * Unlike instance-field MethodHandles, `static final MethodHandle` fields are constant-folded by
 * HotSpot C2 JIT into direct inline native calls (~2–4 ns overhead) and allow C2 Escape Analysis
 * to scalar-replace Mixin `CallbackInfoReturnable` allocations completely.
 *
 * This class must ONLY be initialized after {@link OxideNativeBridge} loads `liboxidemc_native`.
 */
public final class OxideFastHandles {
    private static final Linker LINKER = Linker.nativeLinker();
    private static final Linker.Option CRITICAL_NO_HEAP = Linker.Option.critical(false);
    private static final Linker.Option CRITICAL_HEAP = Linker.Option.critical(true);

    public static final boolean READY;

    private static final MethodHandle UNPACK_BITSTORAGE_U32;
    private static final MethodHandle WORLD_SET_SECTION_FROM_BITSTORAGE;
    private static final MethodHandle WORLD_IS_AABB_OCCLUDED;
    private static final MethodHandle WORLD_IS_POINT_OCCLUDED;
    private static final MethodHandle PERLIN_SAMPLE;
    private static final MethodHandle PERLIN_SAMPLE_EX;
    private static final MethodHandle NORMAL_NOISE_SAMPLE;
    private static final MethodHandle NORMAL_NOISE_SAMPLE_BATCH;
    private static final MethodHandle BLENDED_NOISE_SAMPLE;
    private static final MethodHandle BLENDED_NOISE_SAMPLE_BATCH;
    private static final MethodHandle PERLIN_SIMPLEX_SAMPLE;
    private static final MethodHandle BIOME_VORONOI_CORNER;
    private static final MethodHandle COUNT_SECTION_BLOCKS_FROM_BITSTORAGE;
    private static final MethodHandle COMPUTE_HEIGHTMAP_FROM_BITSTORAGE;
    private static final MethodHandle COMPUTE_MULTI_HEIGHTMAP_FROM_BITSTORAGE;
    private static final MethodHandle DATALAYER_IS_EMPTY;
    private static final MethodHandle DATALAYER_UNIFORM_NIBBLE;
    private static final MethodHandle DATALAYER_FILL;
    private static final MethodHandle DATALAYER_COPY;
    private static final MethodHandle SIMPLEX_SAMPLE_2D;
    private static final MethodHandle SIMPLEX_SAMPLE_3D;
    private static final MethodHandle TRILINEAR_CELL_FILL;

    static {
        SymbolLookup lookup = OxideNativeBridge.activeLookup();
        boolean ok = false;
        MethodHandle mhUnpack = null;
        MethodHandle mhWorldBs = null;
        MethodHandle mhWorldAabb = null;
        MethodHandle mhWorldPt = null;
        MethodHandle mhPerlin = null;
        MethodHandle mhPerlinEx = null;
        MethodHandle mhNormal = null;
        MethodHandle mhNormalBatch = null;
        MethodHandle mhBlended = null;
        MethodHandle mhBlendedBatch = null;
        MethodHandle mhSimplex = null;
        MethodHandle mhVoronoi = null;
        MethodHandle mhCountBlocks = null;
        MethodHandle mhHeightmap = null;
        MethodHandle mhMultiHeightmap = null;
        MethodHandle mhLayerEmpty = null;
        MethodHandle mhLayerUniform = null;
        MethodHandle mhLayerFill = null;
        MethodHandle mhLayerCopy = null;
        MethodHandle mhSimplex2d = null;
        MethodHandle mhSimplex3d = null;
        MethodHandle mhTrilinear = null;

        if (lookup != null) {
            try {
                mhUnpack = LINKER.downcallHandle(
                    lookup.find("oxidemc_unpack_bitstorage_u32").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_LONG,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_INT, ValueLayout.JAVA_LONG, ValueLayout.ADDRESS
                    ),
                    CRITICAL_HEAP
                );
                mhWorldBs = LINKER.downcallHandle(
                    lookup.find("oxidemc_world_set_section_from_bitstorage").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE,
                        ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_INT,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
                    ),
                    CRITICAL_HEAP
                );
                mhWorldAabb = LINKER.downcallHandle(
                    lookup.find("oxidemc_world_is_aabb_occluded").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE,
                        ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                        ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                        ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
                    ),
                    CRITICAL_NO_HEAP
                );
                mhWorldPt = LINKER.downcallHandle(
                    lookup.find("oxidemc_world_is_point_occluded").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE,
                        ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                        ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
                    ),
                    CRITICAL_NO_HEAP
                );
                mhPerlin = LINKER.downcallHandle(
                    lookup.find("oxidemc_perlin_sample").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhPerlinEx = LINKER.downcallHandle(
                    lookup.find("oxidemc_perlin_sample_ex").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_BYTE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhNormal = LINKER.downcallHandle(
                    lookup.find("oxidemc_normal_noise_sample").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG, ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhNormalBatch = LINKER.downcallHandle(
                    lookup.find("oxidemc_normal_noise_sample_batch").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_LONG, ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE,
                        ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                        ValueLayout.JAVA_LONG, ValueLayout.ADDRESS
                    ),
                    CRITICAL_HEAP
                );
                mhBlended = LINKER.downcallHandle(
                    lookup.find("oxidemc_blended_noise_sample").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT
                    ),
                    CRITICAL_NO_HEAP
                );
                mhBlendedBatch = LINKER.downcallHandle(
                    lookup.find("oxidemc_blended_noise_sample_batch").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                        ValueLayout.JAVA_LONG, ValueLayout.ADDRESS
                    ),
                    CRITICAL_HEAP
                );
                mhSimplex = LINKER.downcallHandle(
                    lookup.find("oxidemc_perlin_simplex_sample").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_BYTE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhVoronoi = LINKER.downcallHandle(
                    lookup.find("oxidemc_biome_voronoi_corner").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_INT,
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT
                    ),
                    CRITICAL_NO_HEAP
                );
                mhCountBlocks = LINKER.downcallHandle(
                    lookup.find("oxidemc_count_section_blocks_from_bitstorage").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_LONG,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_INT,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
                    ),
                    CRITICAL_HEAP
                );
                mhHeightmap = LINKER.downcallHandle(
                    lookup.find("oxidemc_compute_heightmap_from_bitstorage").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_INT,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.ADDRESS
                    ),
                    CRITICAL_HEAP
                );
                mhMultiHeightmap = LINKER.downcallHandle(
                    lookup.find("oxidemc_compute_multi_heightmap_from_bitstorage").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_INT,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_LONG,
                        ValueLayout.ADDRESS
                    ),
                    CRITICAL_HEAP
                );
                mhLayerEmpty = LINKER.downcallHandle(
                    lookup.find("oxidemc_datalayer_is_empty").orElseThrow(),
                    FunctionDescriptor.of(ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG),
                    CRITICAL_HEAP
                );
                mhLayerUniform = LINKER.downcallHandle(
                    lookup.find("oxidemc_datalayer_uniform_nibble").orElseThrow(),
                    FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG),
                    CRITICAL_HEAP
                );
                mhLayerFill = LINKER.downcallHandle(
                    lookup.find("oxidemc_datalayer_fill").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_BYTE
                    ),
                    CRITICAL_HEAP
                );
                mhLayerCopy = LINKER.downcallHandle(
                    lookup.find("oxidemc_datalayer_copy").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
                    ),
                    CRITICAL_HEAP
                );
                mhSimplex2d = LINKER.downcallHandle(
                    lookup.find("oxidemc_simplex_sample_2d").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhSimplex3d = LINKER.downcallHandle(
                    lookup.find("oxidemc_simplex_sample_3d").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
                    ),
                    CRITICAL_NO_HEAP
                );
                mhTrilinear = LINKER.downcallHandle(
                    lookup.find("oxidemc_trilinear_cell_fill").orElseThrow(),
                    FunctionDescriptor.of(
                        ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_LONG, ValueLayout.JAVA_LONG,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                        ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                        ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
                    ),
                    CRITICAL_HEAP
                );
                ok = true;
            } catch (Throwable ignored) {
                ok = false;
            }
        }

        UNPACK_BITSTORAGE_U32 = mhUnpack;
        WORLD_SET_SECTION_FROM_BITSTORAGE = mhWorldBs;
        WORLD_IS_AABB_OCCLUDED = mhWorldAabb;
        WORLD_IS_POINT_OCCLUDED = mhWorldPt;
        PERLIN_SAMPLE = mhPerlin;
        PERLIN_SAMPLE_EX = mhPerlinEx;
        NORMAL_NOISE_SAMPLE = mhNormal;
        NORMAL_NOISE_SAMPLE_BATCH = mhNormalBatch;
        BLENDED_NOISE_SAMPLE = mhBlended;
        BLENDED_NOISE_SAMPLE_BATCH = mhBlendedBatch;
        PERLIN_SIMPLEX_SAMPLE = mhSimplex;
        BIOME_VORONOI_CORNER = mhVoronoi;
        COUNT_SECTION_BLOCKS_FROM_BITSTORAGE = mhCountBlocks;
        COMPUTE_HEIGHTMAP_FROM_BITSTORAGE = mhHeightmap;
        COMPUTE_MULTI_HEIGHTMAP_FROM_BITSTORAGE = mhMultiHeightmap;
        DATALAYER_IS_EMPTY = mhLayerEmpty;
        DATALAYER_UNIFORM_NIBBLE = mhLayerUniform;
        DATALAYER_FILL = mhLayerFill;
        DATALAYER_COPY = mhLayerCopy;
        SIMPLEX_SAMPLE_2D = mhSimplex2d;
        SIMPLEX_SAMPLE_3D = mhSimplex3d;
        TRILINEAR_CELL_FILL = mhTrilinear;
        READY = ok;
    }

    private OxideFastHandles() {}

    public static long unpackBitStorageU32(long[] words, int bits, int size, int[] out) throws Throwable {
        return (long) UNPACK_BITSTORAGE_U32.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits, (long) size, MemorySegment.ofArray(out)
        );
    }

    public static boolean worldSetSectionFromBitstorage(
        int sx, int sy, int sz,
        long[] words, int bits,
        byte[] paletteOpaque, int paletteLen
    ) throws Throwable {
        MemorySegment wSeg = (words != null && words.length > 0)
            ? MemorySegment.ofArray(words)
            : MemorySegment.NULL;
        long wLen = words != null ? (long) words.length : 0L;
        return ((byte) WORLD_SET_SECTION_FROM_BITSTORAGE.invokeExact(
            sx, sy, sz, wSeg, wLen, bits, MemorySegment.ofArray(paletteOpaque), (long) paletteLen
        )) != 0;
    }

    public static boolean worldIsAabbOccluded(
        float camX, float camY, float camZ,
        float minX, float minY, float minZ,
        float maxX, float maxY, float maxZ
    ) throws Throwable {
        return ((byte) WORLD_IS_AABB_OCCLUDED.invokeExact(
            camX, camY, camZ, minX, minY, minZ, maxX, maxY, maxZ
        )) != 0;
    }

    public static boolean worldIsPointOccluded(
        float camX, float camY, float camZ,
        float px, float py, float pz
    ) throws Throwable {
        return ((byte) WORLD_IS_POINT_OCCLUDED.invokeExact(camX, camY, camZ, px, py, pz)) != 0;
    }

    public static double perlinSample(long handle, double x, double y, double z) throws Throwable {
        return (double) PERLIN_SAMPLE.invokeExact(handle, x, y, z);
    }

    public static double perlinSampleEx(
        long handle, double x, double y, double z, double yScale, double yMax, boolean useFixedY
    ) throws Throwable {
        return (double) PERLIN_SAMPLE_EX.invokeExact(
            handle, x, y, z, yScale, yMax, (byte) (useFixedY ? 1 : 0)
        );
    }

    public static double normalNoiseSample(
        long h1, long h2, double valueFactor, double x, double y, double z
    ) throws Throwable {
        return (double) NORMAL_NOISE_SAMPLE.invokeExact(h1, h2, valueFactor, x, y, z);
    }

    public static long normalNoiseSampleBatch(
        long h1, long h2, double valueFactor,
        double[] xs, double[] ys, double[] zs, int count, double[] out
    ) throws Throwable {
        return (long) NORMAL_NOISE_SAMPLE_BATCH.invokeExact(
            h1, h2, valueFactor,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(ys), MemorySegment.ofArray(zs),
            (long) count, MemorySegment.ofArray(out)
        );
    }

    public static double blendedNoiseSample(long handle, int bx, int by, int bz) throws Throwable {
        return (double) BLENDED_NOISE_SAMPLE.invokeExact(handle, bx, by, bz);
    }

    public static long blendedNoiseSampleBatch(
        long handle, int[] bxs, int[] bys, int[] bzs, int count, double[] out
    ) throws Throwable {
        return (long) BLENDED_NOISE_SAMPLE_BATCH.invokeExact(
            handle,
            MemorySegment.ofArray(bxs), MemorySegment.ofArray(bys), MemorySegment.ofArray(bzs),
            (long) count, MemorySegment.ofArray(out)
        );
    }

    public static double perlinSimplexSample(
        long handle, double x, double z, boolean useOffsets
    ) throws Throwable {
        return (double) PERLIN_SIMPLEX_SAMPLE.invokeExact(handle, x, z, (byte) (useOffsets ? 1 : 0));
    }

    public static int biomeVoronoiCorner(long seed, int x, int y, int z) throws Throwable {
        return (int) BIOME_VORONOI_CORNER.invokeExact(seed, x, y, z);
    }

    public static long countSectionBlocksFromBitstorage(
        long[] words, int bits, byte[] paletteFlags, int paletteLen
    ) throws Throwable {
        return (long) COUNT_SECTION_BLOCKS_FROM_BITSTORAGE.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteFlags), (long) paletteLen
        );
    }

    public static boolean computeHeightmapFromBitstorage(
        long[] words, int bits, byte[] paletteMask, int paletteLen, byte[] outHeights256
    ) throws Throwable {
        return ((byte) COMPUTE_HEIGHTMAP_FROM_BITSTORAGE.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteMask), (long) paletteLen,
            MemorySegment.ofArray(outHeights256)
        )) != 0;
    }

    public static boolean computeMultiHeightmapFromBitstorage(
        long[] words, int bits, byte[] paletteBitmasks, int paletteLen, int mapCount, byte[] outHeightsFlat
    ) throws Throwable {
        return ((byte) COMPUTE_MULTI_HEIGHTMAP_FROM_BITSTORAGE.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteBitmasks), (long) paletteLen, (long) mapCount,
            MemorySegment.ofArray(outHeightsFlat)
        )) != 0;
    }

    public static boolean dataLayerIsEmpty(byte[] data) throws Throwable {
        return ((byte) DATALAYER_IS_EMPTY.invokeExact(MemorySegment.ofArray(data), (long) data.length)) != 0;
    }

    public static int dataLayerUniformNibble(byte[] data) throws Throwable {
        return (int) DATALAYER_UNIFORM_NIBBLE.invokeExact(MemorySegment.ofArray(data), (long) data.length);
    }

    public static boolean dataLayerFill(byte[] data, int nibble) throws Throwable {
        return ((byte) DATALAYER_FILL.invokeExact(
            MemorySegment.ofArray(data), (long) data.length, (byte) (nibble & 0x0F)
        )) != 0;
    }

    public static boolean dataLayerCopy(byte[] src, byte[] dst) throws Throwable {
        return ((byte) DATALAYER_COPY.invokeExact(
            MemorySegment.ofArray(src), MemorySegment.ofArray(dst), (long) Math.min(src.length, dst.length)
        )) != 0;
    }

    public static double simplexSample2d(long handle, double x, double y) throws Throwable {
        return (double) SIMPLEX_SAMPLE_2D.invokeExact(handle, x, y);
    }

    public static double simplexSample3d(long handle, double x, double y, double z) throws Throwable {
        return (double) SIMPLEX_SAMPLE_3D.invokeExact(handle, x, y, z);
    }

    public static long trilinearCellFill(
        int cellW, int cellH,
        double v000, double v100, double v010, double v110,
        double v001, double v101, double v011, double v111,
        double[] out
    ) throws Throwable {
        return (long) TRILINEAR_CELL_FILL.invokeExact(
            (long) cellW, (long) cellH,
            v000, v100, v010, v110, v001, v101, v011, v111,
            MemorySegment.ofArray(out), (long) out.length
        );
    }
}
