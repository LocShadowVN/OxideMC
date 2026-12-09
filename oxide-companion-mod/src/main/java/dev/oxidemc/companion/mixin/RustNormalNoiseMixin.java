package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Fused Rust dual-Perlin acceleration for `NormalNoise.getValue(x, y, z)` (16–32 octaves per call)
 * via C2 constant-folded `OxideFastHandles` (`Linker.Option.critical(false)`).
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.NormalNoise", remap = false)
public abstract class RustNormalNoiseMixin {
    @Unique
    private volatile long oxide$firstHandle;

    @Unique
    private long oxide$secondHandle;

    @Unique
    private double oxide$valueFactor;

    @Unique
    private void oxide$initNormal() {
        synchronized (this) {
            if (this.oxide$firstHandle != 0L) {
                return;
            }
            OxidePerlinBridge.NormalNoiseData data = OxidePerlinBridge.compileNormalNoise(this);
            if (data != null) {
                this.oxide$secondHandle = data.secondHandle();
                this.oxide$valueFactor = data.valueFactor();
                this.oxide$firstHandle = data.firstHandle();
            } else {
                this.oxide$firstHandle = -1L;
            }
        }
    }

    @Inject(method = "getValue(DDD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustNormalSample(double x, double y, double z, CallbackInfoReturnable<Double> cir) {
        long h1 = this.oxide$firstHandle;
        if (h1 == 0L) {
            this.oxide$initNormal();
            h1 = this.oxide$firstHandle;
        }
        if (h1 <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.normalNoiseSample(
                h1, this.oxide$secondHandle, this.oxide$valueFactor, x, y, z
            );
            OxideMetrics.incNormalNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
