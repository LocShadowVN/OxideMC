package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import net.minecraft.world.level.levelgen.DensityFunction;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Fused 40-octave Rust acceleration for `BlendedNoise.compute` and batch `fillArray` (ABI v6).
 *
 * Uses C2 constant-folded `OxideFastHandles` (`critical(false)` single-point + `critical(true)` zero-copy
 * batch `fillArray` eliminating 99% of FFM boundary crossings during chunk terrain generation).
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.synth.BlendedNoise", remap = false)
public abstract class RustBlendedNoiseMixin {
    @Unique
    private static final ThreadLocal<int[][]> OXIDE$BATCH_COORDS =
        ThreadLocal.withInitial(() -> new int[][] { new int[512], new int[512], new int[512] });

    @Unique
    private volatile long oxide$blendedHandle;

    @Unique
    private long oxide$initBlended() {
        synchronized (this) {
            long h = this.oxide$blendedHandle;
            if (h != 0L) {
                return h;
            }
            long compiled = OxidePerlinBridge.compileBlendedNoise(this);
            h = compiled != 0L ? compiled : -1L;
            this.oxide$blendedHandle = h;
            return h;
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
        long handle = this.oxide$blendedHandle;
        if (handle == 0L) {
            handle = this.oxide$initBlended();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            double val = OxideFastHandles.blendedNoiseSample(handle, ctx.blockX(), ctx.blockY(), ctx.blockZ());
            OxideMetrics.incBlendedNoise();
            cir.setReturnValue(val);
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }

    @Inject(
        method = "fillArray([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$rustBlendedFillArray(
        double[] out,
        DensityFunction.ContextProvider provider,
        CallbackInfo ci
    ) {
        if (out == null || provider == null || out.length < 4) {
            return;
        }
        long handle = this.oxide$blendedHandle;
        if (handle == 0L) {
            handle = this.oxide$initBlended();
        }
        if (handle <= 0L) {
            return;
        }
        try {
            int n = out.length;
            int[][] bufs = OXIDE$BATCH_COORDS.get();
            if (bufs[0].length < n) {
                bufs[0] = new int[n];
                bufs[1] = new int[n];
                bufs[2] = new int[n];
            }
            int[] xs = bufs[0];
            int[] ys = bufs[1];
            int[] zs = bufs[2];
            for (int i = 0; i < n; i++) {
                DensityFunction.FunctionContext ctx = provider.forIndex(i);
                xs[i] = ctx.blockX();
                ys[i] = ctx.blockY();
                zs[i] = ctx.blockZ();
            }
            long done = OxideFastHandles.blendedNoiseSampleBatch(handle, xs, ys, zs, n, out);
            if (done == (long) n) {
                OxideMetrics.addBlendedNoise(n);
                ci.cancel();
            }
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
