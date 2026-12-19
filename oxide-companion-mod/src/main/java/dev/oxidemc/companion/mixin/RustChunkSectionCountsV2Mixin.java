package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideChunkSectionBridge;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * MC 26.4+ variant of {@link RustChunkSectionCountsMixin} for `LevelChunkSection` with dedicated `fluidCount`.
 *
 * Matches MC 26.4+ `LevelChunkSection$1BlockCounter` bit-for-bit:
 * - `nonEmptyBlockCount` = non-air blocks (`(packed & 0xFFFF) - fluidCount`)
 * - `fluidCount` = non-air blocks with non-empty fluid (`(packed >>> 48) & 0xFFFF`)
 * - `tickingBlockCount` = randomly ticking non-air blocks (`(packed >>> 16) & 0xFFFF`)
 * - `tickingFluidCount` = randomly ticking fluids (`(packed >>> 32) & 0xFFFF`)
 */
@Mixin(targets = "net.minecraft.world.level.chunk.LevelChunkSection", remap = false)
public abstract class RustChunkSectionCountsV2Mixin {
    @Shadow
    private short nonEmptyBlockCount;

    @Shadow
    private short fluidCount;

    @Shadow
    private short tickingBlockCount;

    @Shadow
    private short tickingFluidCount;

    @Inject(method = "recalcBlockCounts()V", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustRecalcBlockCountsV2(CallbackInfo ci) {
        long packed = OxideChunkSectionBridge.countSectionBlocks(this, true);
        if (packed != -1L) {
            int legacyNonEmpty = (int) (packed & 0xFFFFL);
            int fluids = (int) ((packed >>> 48) & 0xFFFFL);
            this.nonEmptyBlockCount = (short) (legacyNonEmpty - fluids);
            this.fluidCount = (short) fluids;
            this.tickingBlockCount = (short) ((packed >>> 16) & 0xFFFFL);
            this.tickingFluidCount = (short) ((packed >>> 32) & 0xFFFFL);
            ci.cancel();
        }
    }
}
