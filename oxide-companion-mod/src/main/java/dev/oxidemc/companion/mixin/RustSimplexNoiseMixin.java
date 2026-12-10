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
 * Bit-exact 2D & 3D Rust acceleration for `SimplexNoise.getValue(x, y)` and `getValue(x, y, z)`
 * (End islands, terrain & legacy biome noise) via C2 constant-folded `OxideFastHandles` (ABI v7).
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.SimplexNoise", remap = false)
public abstract class RustSimplexNoiseMixin {
    @Unique
    private volatile long oxide$singleSimplexHandle;

    @Unique
    private long oxide$initSingleSimplex() {
        synchronized (this) {
            long h = this.oxide$singleSimplexHandle;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compileSingleSimplex(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$singleSimplexHandle = h;
            return h;
        }
    }

    @Inject(method = "getValue(DD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustSimplex2d(double x, double y, CallbackInfoReturnable<Double> cir) {
        long handle = this.oxide$singleSimplexHandle;
        if (handle == 0L) {
            handle = this.oxide$initSingleSimplex();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.simplexSample2d(handle, x, y);
            OxideMetrics.incSimplexNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }

    @Inject(method = "getValue(DDD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustSimplex3d(double x, double y, double z, CallbackInfoReturnable<Double> cir) {
        long handle = this.oxide$singleSimplexHandle;
        if (handle == 0L) {
            handle = this.oxide$initSingleSimplex();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.simplexSample3d(handle, x, y, z);
            OxideMetrics.incSimplexNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
