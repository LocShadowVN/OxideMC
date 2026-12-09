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
 * Optional Mixin for the deprecated 6-argument `PerlinNoise.getValue(x, y, z, yScale, yMax, useFixedY)`
 * overload using C2 constant-folded `OxideFastHandles`.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinNoise", remap = false)
public abstract class RustPerlinNoiseExMixin {
    @Unique
    private volatile long oxide$handleEx;

    @Unique
    private long oxide$initHandleEx() {
        synchronized (this) {
            long h = this.oxide$handleEx;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compileHandle(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$handleEx = h;
            return h;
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
        long handle = this.oxide$handleEx;
        if (handle == 0L) {
            handle = this.oxide$initHandleEx();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.perlinSampleEx(handle, x, y, z, yScale, yMax, useFixedY);
            OxideMetrics.incPerlin();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back to vanilla Java
        }
    }
}
