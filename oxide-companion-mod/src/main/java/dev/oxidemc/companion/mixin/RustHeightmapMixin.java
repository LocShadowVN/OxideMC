package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideHeightmapBridge;
import java.util.Set;
import net.minecraft.world.level.chunk.ChunkAccess;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Single-pass top-down Rust BitStorage acceleration for `Heightmap.primeHeightmaps(ChunkAccess, Set)` (ABI v8).
 * Replaces up to 98,304 Java block/predicate calls per chunk with ~1.1 µs Rust SIMD section scans.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.Heightmap", priority = 1200, remap = false)
public abstract class RustHeightmapMixin {
    @Inject(
        method = "primeHeightmaps(Lnet/minecraft/world/level/chunk/ChunkAccess;Ljava/util/Set;)V",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private static void oxide$rustPrimeHeightmaps(ChunkAccess chunk, Set<?> types, CallbackInfo ci) {
        if (OxideHeightmapBridge.primeHeightmaps(chunk, types)) {
            ci.cancel();
        }
    }
}
