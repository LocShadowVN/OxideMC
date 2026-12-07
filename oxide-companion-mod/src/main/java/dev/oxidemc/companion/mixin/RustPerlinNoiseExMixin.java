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
 * Optional Mixin for the deprecated 6-argument `PerlinNoise.getValue(x, y, z, yScale, yMax, useFixedY)`
 * overload when present on a Minecraft build.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.PerlinNoise", remap = false)
public abstract class RustPerlinNoiseExMixin {
    @Unique
    private volatile long oxide$handleEx;

    @Unique
    private volatile boolean oxide$initExDone;

    @Unique
    private long oxide$getOrCompileHandleEx() {
        if (this.oxide$initExDone) {
            return this.oxide$handleEx;
        }
        synchronized (this) {
            if (!this.oxide$initExDone) {
                this.oxide$handleEx = OxidePerlinBridge.compileHandle(this);
                this.oxide$initExDone = true;
            }
            return this.oxide$handleEx;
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
        long handle = this.oxide$getOrCompileHandleEx();
        if (handle == 0L) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            double val = bridge.perlinSampleEx(handle, x, y, z, yScale, yMax, useFixedY);
            OxideMetrics.incPerlin();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back to vanilla Java
        }
    }
}
