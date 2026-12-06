package dev.oxidemc.bridge;

import java.lang.foreign.*;
import java.lang.invoke.MethodHandle;
import java.nio.file.Path;

/**
 * Java 25 Project Panama FFM bridge for `liboxidemc_native` (ABI v2).
 *
 * OxideMC automatically injects:
 *   --enable-native-access=ALL-UNNAMED
 *   -Doxidemc.native.lib=/path/to/liboxidemc_native.so (or .dll / .dylib)
 *
 * Offloads Frustum + Spherical Fog Culling, 3D Greedy Chunk Meshing, 3D DDA Occlusion,
 * Morton Z-order indexing, and bit-packed Palette Pack/Unpack directly to native Rust
 * while preserving 100% compatibility with all Fabric/Quilt Java mods.
 */
public final class OxideNativeBridge {
    public static final int EXPECTED_ABI_VERSION = 2;
    public static final int SECTION_VOLUME = 4096;
    public static final int QUAD_BYTE_SIZE = 8;

    private static final Linker LINKER = Linker.nativeLinker();
    private final SymbolLookup lookup;
    private final MethodHandle abiVersion;
    private final MethodHandle mortonEncode;
    private final MethodHandle cullSectionsBatch;
    private final MethodHandle cullSectionsSphereFrustum;
    private final MethodHandle greedyMeshSection;
    private final MethodHandle isRayOccluded;
    private final MethodHandle packPaletteIndices;
    private final MethodHandle unpackPaletteIndices;

    public OxideNativeBridge(Path libraryPath) {
        this.lookup = SymbolLookup.libraryLookup(libraryPath, Arena.global());

        this.abiVersion = LINKER.downcallHandle(
            lookup.find("oxidemc_abi_version").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT)
        );
        this.mortonEncode = LINKER.downcallHandle(
            lookup.find("oxidemc_morton3d_encode").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_INT)
        );
        this.cullSectionsBatch = LINKER.downcallHandle(
            lookup.find("oxidemc_cull_sections_batch").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, // mvp_col_major (16 floats)
                ValueLayout.ADDRESS, // origins_x
                ValueLayout.ADDRESS, // origins_y
                ValueLayout.ADDRESS, // origins_z
                ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_FLOAT,
                ValueLayout.ADDRESS  // out_visible (u8[])
            )
        );
        this.cullSectionsSphereFrustum = LINKER.downcallHandle(
            lookup.find("oxidemc_cull_sections_sphere_frustum").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,    // mvp_col_major (16 floats)
                ValueLayout.JAVA_FLOAT, // cam_x
                ValueLayout.JAVA_FLOAT, // cam_y
                ValueLayout.JAVA_FLOAT, // cam_z
                ValueLayout.JAVA_FLOAT, // fog_radius
                ValueLayout.ADDRESS,    // origins_x
                ValueLayout.ADDRESS,    // origins_y
                ValueLayout.ADDRESS,    // origins_z
                ValueLayout.JAVA_LONG,  // count
                ValueLayout.JAVA_FLOAT, // section_size
                ValueLayout.ADDRESS     // out_visible (u8[])
            )
        );
        this.greedyMeshSection = LINKER.downcallHandle(
            lookup.find("oxidemc_greedy_mesh_section").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, // voxels (4096 u16)
                ValueLayout.ADDRESS, // out_quads (8 bytes each)
                ValueLayout.JAVA_LONG
            )
        );
        this.isRayOccluded = LINKER.downcallHandle(
            lookup.find("oxidemc_is_ray_occluded").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS, // opaque_bitset (64 u64)
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT,
                ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT, ValueLayout.JAVA_FLOAT
            )
        );
        this.packPaletteIndices = LINKER.downcallHandle(
            lookup.find("oxidemc_pack_palette_indices").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS,   // indices (4096 u16)
                ValueLayout.JAVA_BYTE, // bits_per_entry
                ValueLayout.ADDRESS,   // out_words (u64[])
                ValueLayout.JAVA_LONG  // out_word_cap
            )
        );
        this.unpackPaletteIndices = LINKER.downcallHandle(
            lookup.find("oxidemc_unpack_palette_indices").orElseThrow(),
            FunctionDescriptor.of(
                ValueLayout.JAVA_BYTE,
                ValueLayout.ADDRESS,   // words (u64[])
                ValueLayout.JAVA_LONG, // word_len
                ValueLayout.JAVA_BYTE, // bits_per_entry
                ValueLayout.ADDRESS    // out_indices (4096 u16)
            )
        );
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
}
