package dev.oxidemc.bridge;

import java.lang.foreign.*;
import java.lang.invoke.MethodHandle;
import java.nio.file.Path;

/**
 * Reference Java 25 Project Panama FFM bridge for `liboxidemc_native`.
 *
 * OxideMC automatically injects:
 *   --enable-native-access=ALL-UNNAMED
 *   -Doxidemc.native.lib=/path/to/liboxidemc_native.so (or .dll / .dylib)
 *
 * Any lightweight Fabric/Oxide companion mod can load this bridge to offload
 * Frustum Culling, 3D Greedy Chunk Meshing, and 3D DDA Occlusion directly to Rust
 * while preserving 100% compatibility with all existing Java mods.
 */
public final class OxideNativeBridge {
    private static final Linker LINKER = Linker.nativeLinker();
    private final SymbolLookup lookup;
    private final MethodHandle abiVersion;
    private final MethodHandle mortonEncode;
    private final MethodHandle cullSectionsBatch;
    private final MethodHandle greedyMeshSection;
    private final MethodHandle isRayOccluded;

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

    public long greedyMesh(MemorySegment voxels4096, MemorySegment outQuads, long capacity) throws Throwable {
        return (long) greedyMeshSection.invokeExact(voxels4096, outQuads, capacity);
    }

    public boolean isOccluded(MemorySegment bitset512B, float sx, float sy, float sz, float ex, float ey, float ez) throws Throwable {
        return ((byte) isRayOccluded.invokeExact(bitset512B, sx, sy, sz, ex, ey, ez)) != 0;
    }
}
