package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * MC 26.4+ 6-argument variant of {@link RustEntityOcclusionMixin} (`shouldRender(Entity, Frustum, double, double, double, float)`).
 */
@Mixin(targets = "net.minecraft.client.renderer.entity.EntityRenderDispatcher", remap = false)
public abstract class RustEntityOcclusionV2Mixin {
    @Inject(
        method = "shouldRender(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDDF)Z",
        at = @At("RETURN"),
        cancellable = true,
        require = 0
    )
    private void oxide$cullOccludedEntityV2(
        Entity entity,
        Frustum frustum,
        double camX,
        double camY,
        double camZ,
        float partialTick,
        CallbackInfoReturnable<Boolean> cir
    ) {
        if (cir.getReturnValueZ() && OxideWorldOcclusion.isEntityOccluded(entity, camX, camY, camZ)) {
            cir.setReturnValue(Boolean.FALSE);
        }
    }
}
