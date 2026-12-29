package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import net.minecraft.world.level.chunk.DataLayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Rust SIMD 4-bit chunk lighting `DataLayer` acceleration & automatic uniform compaction (ABI v8).
 *
 * - `getData()`: zero-copy Rust SIMD fill (`oxidemc_datalayer_fill`) when materializing non-zero uniform layers.
 * - `copy()`: ~15 ns Rust 64-bit word scan (`oxidemc_datalayer_uniform_nibble`) collapses dead uniform
 *   2 KiB light arrays back into zero-allocation `new DataLayer(nibble)`, cutting chunk lighting heap/GC
 *   footprint while copying mixed layers via `oxidemc_datalayer_copy`.
 */
@Mixin(targets = "net.minecraft.world.level.chunk.DataLayer", priority = 1200, remap = false)
public abstract class RustDataLayerMixin {
    @Shadow
    protected byte[] data;

    @Shadow
    private int defaultValue;

    @Inject(method = "isEmpty()Z", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustIsEmpty(CallbackInfoReturnable<Boolean> cir) {
        byte[] src = this.data;
        if (src == null) {
            cir.setReturnValue(this.defaultValue == 0);
            return;
        }
        if (src.length != 2048 || !OxideCompanionMod.isFastReady()) {
            return;
        }
        try {
            boolean empty = OxideFastHandles.dataLayerIsEmpty(src);
            OxideMetrics.incLightOp();
            cir.setReturnValue(empty);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }

    @Inject(method = "getData()[B", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustMaterializeData(CallbackInfoReturnable<byte[]> cir) {
        if (this.data != null || this.defaultValue == 0) {
            return;
        }
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return;
            }
        }
        try {
            byte[] out = new byte[2048];
            if (OxideFastHandles.dataLayerFill(out, this.defaultValue)) {
                this.data = out;
                OxideMetrics.incLightOp();
                cir.setReturnValue(out);
            }
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }

    @Inject(method = "copy()Lnet/minecraft/world/level/chunk/DataLayer;", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustCompactOrCopy(CallbackInfoReturnable<DataLayer> cir) {
        byte[] src = this.data;
        if (src == null || src.length != 2048 || ((Object) this).getClass() != DataLayer.class) {
            return;
        }
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return;
            }
        }
        try {
            int uniform = OxideFastHandles.dataLayerUniformNibble(src);
            if (uniform >= 0) {
                OxideMetrics.incLightOp();
                OxideMetrics.incLightCompacted();
                cir.setReturnValue(new DataLayer(uniform));
                return;
            }
            byte[] dst = new byte[2048];
            if (OxideFastHandles.dataLayerCopy(src, dst)) {
                OxideMetrics.incLightOp();
                cir.setReturnValue(new DataLayer(dst));
            }
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
