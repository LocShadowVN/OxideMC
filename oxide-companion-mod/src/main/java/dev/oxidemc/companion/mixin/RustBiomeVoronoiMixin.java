package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideBiomeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.world.level.biome.Biome;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Bit-exact Rust Voronoi biome zoom for `BiomeManager.getBiome(BlockPos)` via C2 constant-folded
 * `OxideFastHandles` (`Linker.Option.critical(false)`). Priority 1200 weaves cleanly atop Lithium.
 */
@Mixin(targets = "net.minecraft.world.level.biome.BiomeManager", priority = 1200, remap = false)
public abstract class RustBiomeVoronoiMixin {
    @Shadow
    @Final
    private long biomeZoomSeed;

    @Unique
    private OxideBiomeBridge.BoundSource oxide$boundSource;

    @Unique
    private boolean oxide$boundChecked;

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
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return;
            }
        }
        OxideBiomeBridge.BoundSource bound = this.oxide$boundSource;
        if (bound == null) {
            if (this.oxide$boundChecked) {
                return;
            }
            bound = OxideBiomeBridge.bind(this);
            this.oxide$boundSource = bound;
            this.oxide$boundChecked = true;
            if (bound == null) {
                return;
            }
        }
        try {
            int bx = pos.getX();
            int by = pos.getY();
            int bz = pos.getZ();
            int corner = OxideFastHandles.biomeVoronoiCorner(this.biomeZoomSeed, bx, by, bz);
            int qx = ((bx - 2) >> 2) + ((corner & 4) != 0 ? 1 : 0);
            int qy = ((by - 2) >> 2) + ((corner & 2) != 0 ? 1 : 0);
            int qz = ((bz - 2) >> 2) + ((corner & 1) != 0 ? 1 : 0);
            Holder<Biome> biome = OxideBiomeBridge.getNoiseBiome(bound, qx, qy, qz);
            if (biome != null) {
                OxideMetrics.incVoronoiBiome();
                cir.setReturnValue(biome);
            }
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
