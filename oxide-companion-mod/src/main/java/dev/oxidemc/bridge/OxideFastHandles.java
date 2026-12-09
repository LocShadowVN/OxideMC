package dev.oxidemc.bridge;

import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;

/**
 * HotSpot C2 Constant-Folded (`static final MethodHandle`) FFM Dispatch Table (ABI v6).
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
    private static final MethodHandle BLENDED_NOISE_SAMPLE;
    private static final MethodHandle BLENDED_NOISE_SAMPLE_BATCH;
    private static final MethodHandle PERLIN_SIMPLEX_SAMPLE;
    private static final MethodHandle BIOME_VORONOI_CORNER;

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
        MethodHandle mhBlended = null;
        MethodHandle mhBlendedBatch = null;
        MethodHandle mhSimplex = null;
        MethodHandle mhVoronoi = null;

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
        BLENDED_NOISE_SAMPLE = mhBlended;
        BLENDED_NOISE_SAMPLE_BATCH = mhBlendedBatch;
        PERLIN_SIMPLEX_SAMPLE = mhSimplex;
        BIOME_VORONOI_CORNER = mhVoronoi;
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
}
