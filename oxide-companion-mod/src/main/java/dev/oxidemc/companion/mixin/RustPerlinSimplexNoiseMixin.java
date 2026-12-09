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
 * Multi-octave 2D Rust acceleration for `PerlinSimplexNoise.getValue(x, z, useNoiseOffsets)` (ABI v6).
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinSimplexNoise", remap = false)
public abstract class RustPerlinSimplexNoiseMixin {
    @Unique
    private volatile long oxide$simplexHandle;

    @Unique
    private long oxide$initSimplex() {
        synchronized (this) {
            long h = this.oxide$simplexHandle;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compilePerlinSimplex(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$simplexHandle = h;
            return h;
        }
    }

    @Inject(method = "getValue(DDZ)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustPerlinSimplexSample(
        double x,
        double z,
        boolean useNoiseOffsets,
        CallbackInfoReturnable<Double> cir
    ) {
        long handle = this.oxide$simplexHandle;
        if (handle == 0L) {
            handle = this.oxide$initSimplex();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.perlinSimplexSample(handle, x, z, useNoiseOffsets);
            OxideMetrics.incSimplexNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
