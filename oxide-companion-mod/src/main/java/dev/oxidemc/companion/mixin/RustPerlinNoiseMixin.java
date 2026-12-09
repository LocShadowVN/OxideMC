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
 * Accelerates multi-octave (3+ octaves) `PerlinNoise.getValue(x, y, z)` via C2 constant-folded
 * `OxideFastHandles` (`Linker.Option.critical(false)`) with 100% IEEE-754 seed parity.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinNoise", remap = false)
public abstract class RustPerlinNoiseMixin {
    // 0L = uninitialized, -1L = fallback to Java, > 0L = live Rust generational handle
    @Unique
    private volatile long oxide$handle;

    @Unique
    private long oxide$initHandle() {
        synchronized (this) {
            long h = this.oxide$handle;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compileHandle(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$handle = h;
            return h;
        }
    }

    @Inject(method = "getValue(DDD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustPerlinSample(double x, double y, double z, CallbackInfoReturnable<Double> cir) {
        long handle = this.oxide$handle;
        if (handle == 0L) {
            handle = this.oxide$initHandle();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.perlinSample(handle, x, y, z);
            OxideMetrics.incPerlin();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back to vanilla Java
        }
    }
}
