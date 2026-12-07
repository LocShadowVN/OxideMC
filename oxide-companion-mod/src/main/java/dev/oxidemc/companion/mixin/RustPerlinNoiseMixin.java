package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxidePerlinBridge;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Accelerates multi-octave world/terrain/biome `PerlinNoise.getValue(...)` via a lock-free,
 * zero-allocation Rust native handle (`Linker.Option.critical(false)`) with 100% IEEE-754 seed parity.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinNoise", remap = false)
public abstract class RustPerlinNoiseMixin {
    @Unique
    private volatile long oxide$handle;

    @Unique
    private volatile boolean oxide$initDone;

    @Unique
    private long oxide$getOrCompileHandle() {
        if (this.oxide$initDone) {
            return this.oxide$handle;
        }
        synchronized (this) {
            if (!this.oxide$initDone) {
                this.oxide$handle = OxidePerlinBridge.compileHandle(this);
                this.oxide$initDone = true;
            }
            return this.oxide$handle;
        }
    }

    @Inject(method = "getValue(DDD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustPerlinSample(double x, double y, double z, CallbackInfoReturnable<Double> cir) {
        long handle = this.oxide$getOrCompileHandle();
        if (handle == 0L) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            cir.setReturnValue(bridge.perlinSample(handle, x, y, z));
        } catch (Throwable ignored) {
            // Fall back to vanilla Java
        }
    }

    @Inject(method = "getValue(DDDDDZ)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustPerlinSampleEx(
        double x,
        double y,
        double z,
        double yScale,
        double yMax,
        boolean useFixedY,
        CallbackInfoReturnable<Double> cir
    ) {
        long handle = this.oxide$getOrCompileHandle();
        if (handle == 0L) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            cir.setReturnValue(bridge.perlinSampleEx(handle, x, y, z, yScale, yMax, useFixedY));
        } catch (Throwable ignored) {
            // Fall back to vanilla Java
        }
    }
}
