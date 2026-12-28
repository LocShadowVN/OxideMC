package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import net.minecraft.world.level.levelgen.DensityFunction;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Fused 40-octave Rust acceleration for `BlendedNoise.compute` (ABI v6).
 *
 * Uses C2 constant-folded `OxideFastHandles` (`critical(false)` single-point).
 * Note: `BlendedNoise` inherits default `fillArray` from `DensityFunction$SimpleFunction`
 * in MC 26.1–26.2, so Mixin cannot `@Inject` directly into `fillArray` on `BlendedNoise`;
 * calls to the inherited default method automatically route through `compute`.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.BlendedNoise", remap = false)
public abstract class RustBlendedNoiseMixin {
    @Unique
    private volatile long oxide$blendedHandle;

    @Unique
    private long oxide$initBlended() {
        synchronized (this) {
            long h = this.oxide$blendedHandle;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compileBlendedNoise(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$blendedHandle = h;
            return h;
        }
    }

    @Inject(
        method = "compute(Lnet/minecraft/world/level/levelgen/DensityFunction$FunctionContext;)D",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$rustBlendedSample(
        DensityFunction.FunctionContext ctx,
        CallbackInfoReturnable<Double> cir
    ) {
        if (ctx == null) {
            return;
        }
        long handle = this.oxide$blendedHandle;
        if (handle == 0L) {
            handle = this.oxide$initBlended();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.blendedNoiseSample(handle, ctx.blockX(), ctx.blockY(), ctx.blockZ());
            OxideMetrics.incBlendedNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
