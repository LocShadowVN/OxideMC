package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Accelerates Minecraft chunk palette unpacking (`SimpleBitStorage.unpack(int[])`) via
 * C2 constant-folded `Linker.Option.critical(true)` into Rust monomorphized SIMD loops.
 */
@Mixin(targets = "net.minecraft.util.SimpleBitStorage", remap = false)
public abstract class RustBitStorageMixin {
    @Shadow
    @Final
    private long[] data;

    @Shadow
    @Final
    private int bits;

    @Shadow
    @Final
    private int size;

    @Inject(method = "unpack([I)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustZeroCopyUnpack(int[] out, CallbackInfo ci) {
        if (out == null || this.size < 256 || out.length < this.size || this.bits < 1 || this.bits > 32) {
            return;
        }
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return;
            }
        }
        try {
            long unpacked = OxideFastHandles.unpackBitStorageU32(this.data, this.bits, this.size, out);
            if (unpacked == (long) this.size) {
                OxideMetrics.incBitStorage();
                ci.cancel();
            }
        } catch (Throwable ignored) {
            // Fall back seamlessly to vanilla Java loop
        }
    }
}
