package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer;
import net.minecraft.world.level.block.entity.BlockEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Rust 3D DDA occlusion culling for BlockEntities (chests, signs, banners, spawners) on MC 1.21.9+ / 26.x
 * (3-argument `tryExtractRenderState` overload).
 */
@Mixin(targets = "net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher", remap = false)
public abstract class RustBlockEntityOcclusionMixin {
    @Inject(
        method = "tryExtractRenderState(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$cullOccludedBlockEntity(
        BlockEntity blockEntity,
        float partialTick,
        ModelFeatureRenderer.CrumblingOverlay crumblingOverlay,
        CallbackInfoReturnable<Object> cir
    ) {
        if (OxideWorldOcclusion.isBlockEntityOccluded(blockEntity)) {
            cir.setReturnValue(null);
        }
    }
}
