package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import net.minecraft.world.level.levelgen.DensityFunction;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Fused 40-octave Rust acceleration for `BlendedNoise.compute(FunctionContext)` (ABI v5).
 *
 * Evaluates all 8 `mainNoise` + 16 `minLimitNoise` + 16 `maxLimitNoise` octaves in a single
 * L1-resident `Linker.Option.critical(false)` downcall with 100% seed-exact terrain parity.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.BlendedNoise", remap = false)
public abstract class RustBlendedNoiseMixin {
    @Unique
    private volatile long oxide$blendedHandle;

    @Unique
    private volatile boolean oxide$blendedInitDone;

    @Unique
    private long oxide$getOrCompileBlended() {
        if (this.oxide$blendedInitDone) {
            return this.oxide$blendedHandle;
        }
        synchronized (this) {
            if (!this.oxide$blendedInitDone) {
                this.oxide$blendedHandle = OxidePerlinBridge.compileBlendedNoise(this);
                this.oxide$blendedInitDone = true;
            }
            return this.oxide$blendedHandle;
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
        long handle = this.oxide$getOrCompileBlended();
        if (handle == 0L) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridge();
        if (bridge == null) {
            return;
        }
        try {
            double val = bridge.blendedNoiseSample(handle, ctx.blockX(), ctx.blockY(), ctx.blockZ());
            OxideMetrics.incBlendedNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
