package dev.oxidemc.bridge;

import java.lang.foreign.*;
import java.lang.invoke.MethodHandle;
import java.nio.file.Path;

/**
 * Java 22+ Project Panama FFM bridge for `liboxidemc_native` (ABI v8).
 *
 * Uses `Linker.Option.critical(true)` for zero-copy heap-array SIMD kernels (SimpleBitStorage unpack/pack,
 * direct bitstorage occlusion/block-count/multi-heightmap scans, 4-bit DataLayer lighting compaction,
 * batch noise/voronoi/AABB, Zlib chunk codec, ImprovedNoise) and `Linker.Option.critical(false)` for
 * lock-free zero-allocation leaf math.
 */
public final class OxideNativeBridge {
    public static final int EXPECTED_ABI_VERSION = 8;
    public static final int SECTION_VOLUME = 4096;
    public static final int QUAD_BYTE_SIZE = 8;

    private static final Linker LINKER = Linker.nativeLinker();
    private static final Linker.Option CRITICAL_NO_HEAP = Linker.Option.critical(false);
    private static final Linker.Option CRITICAL_HEAP = Linker.Option.critical(true);
    private static volatile SymbolLookup ACTIVE_LOOKUP;

    private final SymbolLookup lookup;
    // ABI v1/v2 kernels
    private final MethodHandle abiVersion;
    private final MethodHandle mortonEncode;
    private final MethodHandle cullSectionsBatch;
    private final MethodHandle cullSectionsSphereFrustum;
    private final MethodHandle greedyMeshSection;
    private final MethodHandle isRayOccluded;
    private final MethodHandle packPaletteIndices;
    private final MethodHandle unpackPaletteIndices;
    // ABI v3 live-Mixin kernels
    private final MethodHandle unpackBitStorageU32;
    private final MethodHandle packBitStorageU32;
    private final MethodHandle worldClear;
    private final MethodHandle worldSetSection;
    private final MethodHandle worldSetSectionUniform;
    private final MethodHandle worldIsAabbOccluded;
    private final MethodHandle worldIsPointOccluded;
    private final MethodHandle worldCullAabbsBatch;
    private final MethodHandle improvedNoiseSample;
    private final MethodHandle perlinCreate;
    private final MethodHandle perlinSample;
    private final MethodHandle perlinSampleEx;
    private final MethodHandle normalNoiseSample;
    private final MethodHandle perlinFree;
    // ABI v5 expanded world-gen & Voronoi biome kernels
    private final MethodHandle blendedNoiseCreate;
    private final MethodHandle blendedNoiseSample;
    private final MethodHandle blendedNoiseFree;
    private final MethodHandle perlinSimplexCreate;
    private final MethodHandle perlinSimplexSample;
    private final MethodHandle perlinSimplexFree;
    private final MethodHandle biomeVoronoiCorner;
    // ABI v6 deep zero-copy chunk-section & batch kernels
    private final MethodHandle worldSetSectionFromBitstorage;
    private final MethodHandle countSectionBlocksFromBitstorage;
    private final MethodHandle computeHeightmapFromBitstorage;
    private final MethodHandle perlinSampleBatch;
    private final MethodHandle normalNoiseSampleBatch;
    private final MethodHandle blendedNoiseSampleBatch;
    private final MethodHandle perlinSimplexSampleBatch;
    private final MethodHandle biomeVoronoiCornersBatch;
    // ABI v7 deep lighting, Simplex 2D/3D, trilinear NoiseChunk, Zlib & AABB broadphase kernels
    private final MethodHandle dataLayerIsEmpty;
    private final MethodHandle dataLayerFill;
    private final MethodHandle dataLayerCopy;
    private final MethodHandle dataLayerUnpack4096;
    private final MethodHandle simplexCreate;
    private final MethodHandle simplexSample2d;
    private final MethodHandle simplexSample3d;
    private final MethodHandle simplexFree;
    private final MethodHandle trilinearCellFill;
    private final MethodHandle zlibCompress;
    private final MethodHandle zlibDecompress;
    private final MethodHandle aabbIntersectBatch;
    private final MethodHandle distanceSqFilterBatch;
    // ABI v8 DataLayer uniform compaction & single-pass multi-heightmap BitStorage scan
    private final MethodHandle dataLayerUniformNibble;
    private final MethodHandle computeMultiHeightmapFromBitstorage;

    public OxideNativeBridge(Path libraryPath) {
        this.lookup = SymbolLookup.libraryLookup(libraryPath, Arena.global());
        if (ACTIVE_LOOKUP == null) {
            ACTIVE_LOOKUP = this.lookup;
        }

        this.abiVersion = LINKER.downcallHandle(
            lookup.find("oxidemc_abi_version").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT),
            CRITICAL_NO_HEAP
        );
        this.mortonEncode = LINKER.downcallHandle(
            lookup.find("oxidemc_morton3d_encode").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT),
            CRITICAL_NO_HEAP
        );
        this.cullSectionsBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_cull_sections_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.ADDRESS
            )
        );
        this.cullSectionsSphereFrustum = LINKER.downcallHandle(
            lookup.find("oxidemc_cull_sections_sphere_frustum").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.ADDRESS
            )
        );
        this.greedyMeshSection = LINKER.downcallHandle(
            lookup.find("oxidemc_greedy_mesh_section").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG
            )
        );
        this.isRayOccluded = LINKER.downcallHandle(
            lookup.find("oxidemc_is_ray_occluded").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
            )
        );
        this.packPaletteIndices = LINKER.downcallHandle(
            lookup.find("oxidemc_pack_palette_indices").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG
            )
        );
        this.unpackPaletteIndices = LINKER.downcallHandle(
            lookup.find("oxidemc_unpack_palette_indices").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS
            )
        );

        // ABI v3 zero-copy critical heap kernels
        this.unpackBitStorageU32 = LINKER.downcallHandle(
            lookup.find("oxidemc_unpack_bitstorage_u32").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.packBitStorageU32 = LINKER.downcallHandle(
            lookup.find("oxidemc_pack_bitstorage_u32").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );

        // ABI v5 Lock-Free Seqlock World 3D DDA Occlusion Grid (readers are 100% lock-free -> CRITICAL_NO_HEAP!)
        this.worldClear = LINKER.downcallHandle(
            lookup.find("oxidemc_world_clear").orElseThrow(),
            FunctionDescriptor.ofVoid()
        );
        this.worldSetSection = LINKER.downcallHandle(
            lookup.find("oxidemc_world_set_section").orElseThrow(),
            FunctionDescriptor.ofVoid(
                ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS
            )
        );
        this.worldSetSectionUniform = LINKER.downcallHandle(
            lookup.find("oxidemc_world_set_section_uniform").orElseThrow(),
            FunctionDescriptor.ofVoid(
                ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT,
                ValueLayout.JAVA_BYTE
            )
        );
        this.worldIsAabbOccluded = LINKER.downcallHandle(
            lookup.find("oxidemc_world_is_aabb_occluded").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
            ),
            CRITICAL_NO_HEAP
        );
        this.worldIsPointOccluded = LINKER.downcallHandle(
            lookup.find("oxidemc_world_is_point_occluded").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
            ),
            CRITICAL_NO_HEAP
        );
        this.worldCullAabbsBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_world_cull_aabbs_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            )
        );

        // ABI v3 Bit-Exact Perlin Noise kernels
        this.improvedNoiseSample = LINKER.downcallHandle(
            lookup.find("oxidemc_improved_noise_sample").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
            ),
            CRITICAL_HEAP
        );
        this.perlinCreate = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_create").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE
            )
        );
        this.perlinSample = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_sample").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
            ),
            CRITICAL_NO_HEAP
        );
        this.perlinSampleEx = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_sample_ex").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_BYTE
            ),
            CRITICAL_NO_HEAP
        );
        this.normalNoiseSample = LINKER.downcallHandle(
            lookup.find("oxidemc_normal_noise_sample").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
            ),
            CRITICAL_NO_HEAP
        );
        this.perlinFree = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_free").orElseThrow(),
            FunctionDescriptor.ofVoid(ValueLayout.JAVA_LONG)
        );

        // ABI v5 BlendedNoise (40-oct), PerlinSimplexNoise (2D), and Voronoi Biome kernels
        this.blendedNoiseCreate = LINKER.downcallHandle(
            lookup.find("oxidemc_blended_noise_create").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE
            )
        );
        this.blendedNoiseSample = LINKER.downcallHandle(
            lookup.find("oxidemc_blended_noise_sample").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT
            ),
            CRITICAL_NO_HEAP
        );
        this.blendedNoiseFree = LINKER.downcallHandle(
            lookup.find("oxidemc_blended_noise_free").orElseThrow(),
            FunctionDescriptor.ofVoid(ValueLayout.JAVA_LONG)
        );
        this.perlinSimplexCreate = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_simplex_create").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE
            )
        );
        this.perlinSimplexSample = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_simplex_sample").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_BYTE
            ),
            CRITICAL_NO_HEAP
        );
        this.perlinSimplexFree = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_simplex_free").orElseThrow(),
            FunctionDescriptor.ofVoid(ValueLayout.JAVA_LONG)
        );
        this.biomeVoronoiCorner = LINKER.downcallHandle(
            lookup.find("oxidemc_biome_voronoi_corner").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT
            ),
            CRITICAL_NO_HEAP
        );

        // ABI v6 deep zero-copy chunk-section & batch kernels
        this.worldSetSectionFromBitstorage = LINKER.downcallHandle(
            lookup.find("oxidemc_world_set_section_from_bitstorage").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT,
                ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.countSectionBlocksFromBitstorage = LINKER.downcallHandle(
            lookup.find("oxidemc_count_section_blocks_from_bitstorage").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.computeHeightmapFromBitstorage = LINKER.downcallHandle(
            lookup.find("oxidemc_compute_heightmap_from_bitstorage").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.perlinSampleBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_sample_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.normalNoiseSampleBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_normal_noise_sample_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.blendedNoiseSampleBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_blended_noise_sample_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.perlinSimplexSampleBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_perlin_simplex_sample_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_BYTE,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
        this.biomeVoronoiCornersBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_biome_voronoi_corners_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );

        // ABI v7 deep lighting, Simplex 2D/3D, trilinear cell, Zlib & broadphase kernels
        this.dataLayerIsEmpty = LINKER.downcallHandle(
            lookup.find("oxidemc_datalayer_is_empty").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG),
            CRITICAL_HEAP
        );
        this.dataLayerFill = LINKER.downcallHandle(
            lookup.find("oxidemc_datalayer_fill").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_BYTE
            ),
            CRITICAL_HEAP
        );
        this.dataLayerCopy = LINKER.downcallHandle(
            lookup.find("oxidemc_datalayer_copy").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE, ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.dataLayerUnpack4096 = LINKER.downcallHandle(
            lookup.find("oxidemc_datalayer_unpack_4096").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.simplexCreate = LINKER.downcallHandle(
            lookup.find("oxidemc_simplex_create").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_LONG, ValueLayout.ADDRESS)
        );
        this.simplexSample2d = LINKER.downcallHandle(
            lookup.find("oxidemc_simplex_sample_2d").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
            ),
            CRITICAL_NO_HEAP
        );
        this.simplexSample3d = LINKER.downcallHandle(
            lookup.find("oxidemc_simplex_sample_3d").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_LONG, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE
            ),
            CRITICAL_NO_HEAP
        );
        this.simplexFree = LINKER.downcallHandle(
            lookup.find("oxidemc_simplex_free").orElseThrow(),
            FunctionDescriptor.ofVoid(ValueLayout.JAVA_LONG)
        );
        this.trilinearCellFill = LINKER.downcallHandle(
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
        this.zlibCompress = LINKER.downcallHandle(
            lookup.find("oxidemc_zlib_compress").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_INT
            ),
            CRITICAL_HEAP
        );
        this.zlibDecompress = LINKER.downcallHandle(
            lookup.find("oxidemc_zlib_decompress").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.aabbIntersectBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_aabb_intersect_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG
            ),
            CRITICAL_HEAP
        );
        this.distanceSqFilterBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_distance_sq_filter_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE, ValueLayout.JAVA_DOUBLE,
                ValueLayout.JAVA_DOUBLE,
                ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.JAVA_LONG, ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );

        // ABI v8 DataLayer uniform compaction & single-pass multi-heightmap scan
        this.dataLayerUniformNibble = LINKER.downcallHandle(
            lookup.find("oxidemc_datalayer_uniform_nibble").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG),
            CRITICAL_HEAP
        );
        this.computeMultiHeightmapFromBitstorage = LINKER.downcallHandle(
            lookup.find("oxidemc_compute_multi_heightmap_from_bitstorage").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_INT,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS
            ),
            CRITICAL_HEAP
        );
    }

    public static SymbolLookup activeLookup() {
        return ACTIVE_LOOKUP;
    }

    public static OxideNativeBridge loadFromSystemProperty() {
        String lib = System.getProperty("oxidemc.native.lib");
        if (lib == null || lib.isBlank()) {
            return null;
        }
        return new OxideNativeBridge(Path.of(lib));
    }

    public int abiVersion() throws Throwable {
        return (int) abiVersion.invokeExact();
    }

    public int mortonEncode(int x, int y, int z) throws Throwable {
        return (int) mortonEncode.invokeExact(x, y, z);
    }

    public long cullSectionsBatch(
        MemorySegment mvp16,
        MemorySegment originsX,
        MemorySegment originsY,
        MemorySegment originsZ,
        long count,
        float sectionSize,
        MemorySegment outVisible
    ) throws Throwable {
        return (long) cullSectionsBatch.invokeExact(
            mvp16, originsX, originsY, originsZ, count, sectionSize, outVisible
        );
    }

    public long cullSectionsSphereFrustum(
        MemorySegment mvp16,
        float camX,
        float camY,
        float camZ,
        float fogRadius,
        MemorySegment originsX,
        MemorySegment originsY,
        MemorySegment originsZ,
        long count,
        float sectionSize,
        MemorySegment outVisible
    ) throws Throwable {
        return (long) cullSectionsSphereFrustum.invokeExact(
            mvp16, camX, camY, camZ, fogRadius,
            originsX, originsY, originsZ, count, sectionSize, outVisible
        );
    }

    public long greedyMesh(MemorySegment voxels4096, MemorySegment outQuads, long capacity) throws Throwable {
        return (long) greedyMeshSection.invokeExact(voxels4096, outQuads, capacity);
    }

    public boolean isOccluded(
        MemorySegment bitset512B,
        float sx, float sy, float sz,
        float ex, float ey, float ez
    ) throws Throwable {
        return ((byte) isRayOccluded.invokeExact(bitset512B, sx, sy, sz, ex, ey, ez)) != 0;
    }

    public long packPalette(
        MemorySegment indices4096,
        byte bitsPerEntry,
        MemorySegment outWords,
        long wordCap
    ) throws Throwable {
        return (long) packPaletteIndices.invokeExact(indices4096, bitsPerEntry, outWords, wordCap);
    }

    public boolean unpackPalette(
        MemorySegment words,
        long wordLen,
        byte bitsPerEntry,
        MemorySegment outIndices4096
    ) throws Throwable {
        return ((byte) unpackPaletteIndices.invokeExact(words, wordLen, bitsPerEntry, outIndices4096)) != 0;
    }

    /** Zero-copy Java heap unpack matching `SimpleBitStorage.unpack(int[])`. */
    public long unpackBitStorageU32(long[] words, int bits, int size, int[] out) throws Throwable {
        return (long) unpackBitStorageU32.invokeExact(
            MemorySegment.ofArray(words),
            (long) words.length,
            bits,
            (long) size,
            MemorySegment.ofArray(out)
        );
    }

    /** Zero-copy Java heap pack matching `SimpleBitStorage`. */
    public long packBitStorageU32(int[] src, int bits, long[] outWords) throws Throwable {
        return (long) packBitStorageU32.invokeExact(
            MemorySegment.ofArray(src),
            (long) src.length,
            bits,
            MemorySegment.ofArray(outWords),
            (long) outWords.length
        );
    }

    public void worldClear() throws Throwable {
        worldClear.invokeExact();
    }

    public void worldSetSection(int sx, int sy, int sz, MemorySegment bits64OffHeap) throws Throwable {
        worldSetSection.invokeExact(sx, sy, sz, bits64OffHeap);
    }

    public void worldSetSectionUniform(int sx, int sy, int sz, boolean allOpaque) throws Throwable {
        worldSetSectionUniform.invokeExact(sx, sy, sz, (byte) (allOpaque ? 1 : 0));
    }

    public boolean worldIsAabbOccluded(
        float camX, float camY, float camZ,
        float minX, float minY, float minZ,
        float maxX, float maxY, float maxZ
    ) throws Throwable {
        return ((byte) worldIsAabbOccluded.invokeExact(
            camX, camY, camZ, minX, minY, minZ, maxX, maxY, maxZ
        )) != 0;
    }

    public boolean worldIsPointOccluded(
        float camX, float camY, float camZ,
        float px, float py, float pz
    ) throws Throwable {
        return ((byte) worldIsPointOccluded.invokeExact(camX, camY, camZ, px, py, pz)) != 0;
    }

    public long worldCullAabbsBatch(
        float camX, float camY, float camZ,
        MemorySegment minXs, MemorySegment minYs, MemorySegment minZs,
        MemorySegment maxXs, MemorySegment maxYs, MemorySegment maxZs,
        long count,
        MemorySegment outVisible
    ) throws Throwable {
        return (long) worldCullAabbsBatch.invokeExact(
            camX, camY, camZ, minXs, minYs, minZs, maxXs, maxYs, maxZs, count, outVisible
        );
    }

    public double improvedNoiseSample(
        byte[] perm256,
        double xo, double yo, double zo,
        double x, double y, double z,
        double yScale, double yMax
    ) throws Throwable {
        return (double) improvedNoiseSample.invokeExact(
            MemorySegment.ofArray(perm256), xo, yo, zo, x, y, z, yScale, yMax
        );
    }

    public long perlinCreate(
        long count,
        MemorySegment presentMask,
        MemorySegment amplitudes,
        MemorySegment xos,
        MemorySegment yos,
        MemorySegment zos,
        MemorySegment perms,
        double lowestFreqInput,
        double lowestFreqValue
    ) throws Throwable {
        return (long) perlinCreate.invokeExact(
            count, presentMask, amplitudes, xos, yos, zos, perms, lowestFreqInput, lowestFreqValue
        );
    }

    public double perlinSample(long handle, double x, double y, double z) throws Throwable {
        return (double) perlinSample.invokeExact(handle, x, y, z);
    }

    public double perlinSampleEx(
        long handle,
        double x, double y, double z,
        double yScale, double yMax,
        boolean useFixedY
    ) throws Throwable {
        return (double) perlinSampleEx.invokeExact(
            handle, x, y, z, yScale, yMax, (byte) (useFixedY ? 1 : 0)
        );
    }

    public double normalNoiseSample(
        long firstHandle,
        long secondHandle,
        double valueFactor,
        double x, double y, double z
    ) throws Throwable {
        return (double) normalNoiseSample.invokeExact(
            firstHandle, secondHandle, valueFactor, x, y, z
        );
    }

    public void perlinFree(long handle) throws Throwable {
        perlinFree.invokeExact(handle);
    }

    public long blendedNoiseCreate(
        MemorySegment presentMask,
        MemorySegment xos,
        MemorySegment yos,
        MemorySegment zos,
        MemorySegment perms,
        double xzMultiplier,
        double yMultiplier,
        double xzFactor,
        double yFactor,
        double smearScaleMultiplier
    ) throws Throwable {
        return (long) blendedNoiseCreate.invokeExact(
            presentMask, xos, yos, zos, perms,
            xzMultiplier, yMultiplier, xzFactor, yFactor, smearScaleMultiplier
        );
    }

    public double blendedNoiseSample(long handle, int bx, int by, int bz) throws Throwable {
        return (double) blendedNoiseSample.invokeExact(handle, bx, by, bz);
    }

    public void blendedNoiseFree(long handle) throws Throwable {
        blendedNoiseFree.invokeExact(handle);
    }

    public long perlinSimplexCreate(
        long count,
        MemorySegment presentMask,
        MemorySegment xos,
        MemorySegment yos,
        MemorySegment perms,
        double highestFreqInput,
        double highestFreqValue
    ) throws Throwable {
        return (long) perlinSimplexCreate.invokeExact(
            count, presentMask, xos, yos, perms, highestFreqInput, highestFreqValue
        );
    }

    public double perlinSimplexSample(long handle, double x, double z, boolean useOffsets) throws Throwable {
        return (double) perlinSimplexSample.invokeExact(handle, x, z, (byte) (useOffsets ? 1 : 0));
    }

    public void perlinSimplexFree(long handle) throws Throwable {
        perlinSimplexFree.invokeExact(handle);
    }

    public int biomeVoronoiCorner(long biomeZoomSeed, int x, int y, int z) throws Throwable {
        return (int) biomeVoronoiCorner.invokeExact(biomeZoomSeed, x, y, z);
    }

    /** Zero-copy direct SimpleBitStorage -> Rust WorldOcclusionGrid upload (~1 µs per section). */
    public boolean worldSetSectionFromBitstorage(
        int sx, int sy, int sz,
        long[] words, int bits,
        byte[] paletteOpaque, int paletteLen
    ) throws Throwable {
        MemorySegment wSeg = (words != null && words.length > 0)
            ? MemorySegment.ofArray(words)
            : MemorySegment.NULL;
        long wLen = words != null ? (long) words.length : 0L;
        return ((byte) worldSetSectionFromBitstorage.invokeExact(
            sx, sy, sz, wSeg, wLen, bits, MemorySegment.ofArray(paletteOpaque), (long) paletteLen
        )) != 0;
    }

    /** Zero-copy chunk-section block counts directly from SimpleBitStorage (`-1L` on error). */
    public long countSectionBlocksFromBitstorage(
        long[] words, int bits, byte[] paletteFlags, int paletteLen
    ) throws Throwable {
        return (long) countSectionBlocksFromBitstorage.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteFlags), (long) paletteLen
        );
    }

    /** Zero-copy 256-column local heightmap computation directly from SimpleBitStorage. */
    public boolean computeHeightmapFromBitstorage(
        long[] words, int bits, byte[] paletteMask, int paletteLen, byte[] outHeights256
    ) throws Throwable {
        return ((byte) computeHeightmapFromBitstorage.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteMask), (long) paletteLen,
            MemorySegment.ofArray(outHeights256)
        )) != 0;
    }

    public long perlinSampleBatch(
        long handle, double[] xs, double[] ys, double[] zs, int count, double[] out
    ) throws Throwable {
        return (long) perlinSampleBatch.invokeExact(
            handle,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(ys), MemorySegment.ofArray(zs),
            (long) count, MemorySegment.ofArray(out)
        );
    }

    public long normalNoiseSampleBatch(
        long h1, long h2, double valueFactor,
        double[] xs, double[] ys, double[] zs, int count, double[] out
    ) throws Throwable {
        return (long) normalNoiseSampleBatch.invokeExact(
            h1, h2, valueFactor,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(ys), MemorySegment.ofArray(zs),
            (long) count, MemorySegment.ofArray(out)
        );
    }

    public long blendedNoiseSampleBatch(
        long handle, int[] bxs, int[] bys, int[] bzs, int count, double[] out
    ) throws Throwable {
        return (long) blendedNoiseSampleBatch.invokeExact(
            handle,
            MemorySegment.ofArray(bxs), MemorySegment.ofArray(bys), MemorySegment.ofArray(bzs),
            (long) count, MemorySegment.ofArray(out)
        );
    }

    public long perlinSimplexSampleBatch(
        long handle, double[] xs, double[] zs, boolean useOffsets, int count, double[] out
    ) throws Throwable {
        return (long) perlinSimplexSampleBatch.invokeExact(
            handle,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(zs),
            (byte) (useOffsets ? 1 : 0), (long) count, MemorySegment.ofArray(out)
        );
    }

    public long biomeVoronoiCornersBatch(
        long seed, int[] xs, int[] ys, int[] zs, int count, byte[] outCorners
    ) throws Throwable {
        return (long) biomeVoronoiCornersBatch.invokeExact(
            seed,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(ys), MemorySegment.ofArray(zs),
            (long) count, MemorySegment.ofArray(outCorners)
        );
    }

    public boolean dataLayerIsEmpty(byte[] data) throws Throwable {
        return ((byte) dataLayerIsEmpty.invokeExact(MemorySegment.ofArray(data), (long) data.length)) != 0;
    }

    public boolean dataLayerFill(byte[] data, int nibble) throws Throwable {
        return ((byte) dataLayerFill.invokeExact(
            MemorySegment.ofArray(data), (long) data.length, (byte) (nibble & 0x0F)
        )) != 0;
    }

    public boolean dataLayerCopy(byte[] src, byte[] dst) throws Throwable {
        return ((byte) dataLayerCopy.invokeExact(
            MemorySegment.ofArray(src), MemorySegment.ofArray(dst), (long) Math.min(src.length, dst.length)
        )) != 0;
    }

    public long dataLayerUnpack4096(byte[] src, byte[] dst) throws Throwable {
        return (long) dataLayerUnpack4096.invokeExact(
            MemorySegment.ofArray(src), (long) src.length, MemorySegment.ofArray(dst), (long) dst.length
        );
    }

    public long simplexCreate(MemorySegment perm256) throws Throwable {
        return (long) simplexCreate.invokeExact(perm256);
    }

    public double simplexSample2d(long handle, double x, double y) throws Throwable {
        return (double) simplexSample2d.invokeExact(handle, x, y);
    }

    public double simplexSample3d(long handle, double x, double y, double z) throws Throwable {
        return (double) simplexSample3d.invokeExact(handle, x, y, z);
    }

    public void simplexFree(long handle) throws Throwable {
        simplexFree.invokeExact(handle);
    }

    public long trilinearCellFill(
        int cellW, int cellH,
        double v000, double v100, double v010, double v110,
        double v001, double v101, double v011, double v111,
        double[] out
    ) throws Throwable {
        return (long) trilinearCellFill.invokeExact(
            (long) cellW, (long) cellH,
            v000, v100, v010, v110, v001, v101, v011, v111,
            MemorySegment.ofArray(out), (long) out.length
        );
    }

    public long zlibCompress(byte[] src, int srcLen, byte[] dst, int level) throws Throwable {
        return (long) zlibCompress.invokeExact(
            MemorySegment.ofArray(src), (long) srcLen, MemorySegment.ofArray(dst), (long) dst.length, level
        );
    }

    public long zlibDecompress(byte[] src, int srcLen, byte[] dst) throws Throwable {
        return (long) zlibDecompress.invokeExact(
            MemorySegment.ofArray(src), (long) srcLen, MemorySegment.ofArray(dst), (long) dst.length
        );
    }

    public long aabbIntersectBatch(
        double qMinX, double qMinY, double qMinZ, double qMaxX, double qMaxY, double qMaxZ,
        double[] minXs, double[] minYs, double[] minZs,
        double[] maxXs, double[] maxYs, double[] maxZs,
        int count, int[] outIndices
    ) throws Throwable {
        return (long) aabbIntersectBatch.invokeExact(
            qMinX, qMinY, qMinZ, qMaxX, qMaxY, qMaxZ,
            MemorySegment.ofArray(minXs), MemorySegment.ofArray(minYs), MemorySegment.ofArray(minZs),
            MemorySegment.ofArray(maxXs), MemorySegment.ofArray(maxYs), MemorySegment.ofArray(maxZs),
            (long) count, MemorySegment.ofArray(outIndices), (long) outIndices.length
        );
    }

    public long distanceSqFilterBatch(
        double cx, double cy, double cz, double maxDistSq,
        double[] xs, double[] ys, double[] zs, int count, byte[] outMask
    ) throws Throwable {
        return (long) distanceSqFilterBatch.invokeExact(
            cx, cy, cz, maxDistSq,
            MemorySegment.ofArray(xs), MemorySegment.ofArray(ys), MemorySegment.ofArray(zs),
            (long) count, MemorySegment.ofArray(outMask)
        );
    }

    public int dataLayerUniformNibble(byte[] data) throws Throwable {
        return (int) dataLayerUniformNibble.invokeExact(MemorySegment.ofArray(data), (long) data.length);
    }

    public boolean computeMultiHeightmapFromBitstorage(
        long[] words, int bits, byte[] paletteBitmasks, int paletteLen, int mapCount, byte[] outHeightsFlat
    ) throws Throwable {
        return ((byte) computeMultiHeightmapFromBitstorage.invokeExact(
            MemorySegment.ofArray(words), (long) words.length, bits,
            MemorySegment.ofArray(paletteBitmasks), (long) paletteLen, (long) mapCount,
            MemorySegment.ofArray(outHeightsFlat)
        )) != 0;
    }
}
