package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Bit-exact Rust Voronoi biome zoom for `BiomeManager.getBiome(BlockPos)` (ABI v5).
 * Automatically yields to Lithium if loaded; accelerates foliage/water/chunk biome lookups otherwise.
 */
@Mixin(targets = "net.minecraft.world.level.biome.BiomeManager", remap = false)
public abstract class RustBiomeVoronoiMixin {
    @Shadow
    @Final
    private BiomeManager.NoiseBiomeSource noiseBiomeSource;

    @Shadow
    @Final
    private long biomeZoomSeed;

    @Inject(
        method = "getBiome(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/core/Holder;",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$rustVoronoiBiome(BlockPos pos, CallbackInfoReturnable<Holder<Biome>> cir) {
        if (pos == null) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            int bx = pos.getX();
            int by = pos.getY();
            int bz = pos.getZ();
            int corner = bridge.biomeVoronoiCorner(this.biomeZoomSeed, bx, by, bz);
            int qx = ((bx - 2) >> 2) + ((corner & 4) != 0 ? 1 : 0);
            int qy = ((by - 2) >> 2) + ((corner & 2) != 0 ? 1 : 0);
            int qz = ((bz - 2) >> 2) + ((corner & 1) != 0 ? 1 : 0);
            OxideMetrics.incVoronoiBiome();
            cir.setReturnValue(this.noiseBiomeSource.getNoiseBiome(qx, qy, qz));
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
