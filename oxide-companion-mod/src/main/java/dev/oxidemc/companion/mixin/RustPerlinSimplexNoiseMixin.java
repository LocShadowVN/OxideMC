package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Multi-octave 2D Rust acceleration for `PerlinSimplexNoise.getValue(x, z, useNoiseOffsets)` (ABI v5).
 * Speeds up biome climate, surface rules, and End island terrain generation with 100% seed parity.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinSimplexNoise", remap = false)
public abstract class RustPerlinSimplexNoiseMixin {
    @Unique
    private volatile long oxide$simplexHandle;

    @Unique
    private volatile boolean oxide$simplexInitDone;

    @Unique
    private long oxide$getOrCompileSimplex() {
        if (this.oxide$simplexInitDone) {
            return this.oxide$simplexHandle;
        }
        synchronized (this) {
            if (!this.oxide$simplexInitDone) {
                this.oxide$simplexHandle = OxidePerlinBridge.compilePerlinSimplex(this);
                this.oxide$simplexInitDone = true;
            }
            return this.oxide$simplexHandle;
        }
    }

    @Inject(method = "getValue(DDZ)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustPerlinSimplexSample(
        double x,
        double z,
        boolean useNoiseOffsets,
        CallbackInfoReturnable<Double> cir
    ) {
        long handle = this.oxide$getOrCompileSimplex();
        if (handle == 0L) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            double val = bridge.perlinSimplexSample(handle, x, z, useNoiseOffsets);
            OxideMetrics.incSimplexNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
