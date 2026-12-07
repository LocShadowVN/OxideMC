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
 * Fused Rust dual-Perlin acceleration for `NormalNoise.getValue(x, y, z)` (16–32 octaves per call
 * in one zero-allocation `Linker.Option.critical(false)` downcall — major boost during Creative flying).
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.NormalNoise", remap = false)
public abstract class RustNormalNoiseMixin {
    @Unique
    private volatile OxidePerlinBridge.NormalNoiseData oxide$normalData;

    @Unique
    private volatile boolean oxide$normalInitDone;

    @Unique
    private OxidePerlinBridge.NormalNoiseData oxide$getOrCompileNormal() {
        if (this.oxide$normalInitDone) {
            return this.oxide$normalData;
        }
        synchronized (this) {
            if (!this.oxide$normalInitDone) {
                this.oxide$normalData = OxidePerlinBridge.compileNormalNoise(this);
                this.oxide$normalInitDone = true;
            }
            return this.oxide$normalData;
        }
    }

    @Inject(method = "getValue(DDD)D", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustNormalSample(double x, double y, double z, CallbackInfoReturnable<Double> cir) {
        OxidePerlinBridge.NormalNoiseData data = this.oxide$getOrCompileNormal();
        if (data == null) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            double val = bridge.normalNoiseSample(
                data.firstHandle(),
                data.secondHandle(),
                data.valueFactor(),
                x, y, z
            );
            OxideMetrics.incNormalNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
