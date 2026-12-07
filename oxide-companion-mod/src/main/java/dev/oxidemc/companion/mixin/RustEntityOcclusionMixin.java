package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Rust 3D Amanatides–Woo DDA entity occlusion culling stacked on top of Sodium/Vanilla frustum culling.
 * Only tests entities that already passed the frustum check, skipping mobs/items completely hidden behind walls.
 */
@Mixin(targets = "net.minecraft.client.renderer.entity.EntityRenderDispatcher", remap = false)
public abstract class RustEntityOcclusionMixin {
    @Inject(
        method = "shouldRender(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/client/renderer/culling/Frustum;DDD)Z",
        at = @At("RETURN"),
        cancellable = true,
        require = 0
    )
    private void oxide$cullOccludedEntity(
        Entity entity,
        Frustum frustum,
        double camX,
        double camY,
        double camZ,
        CallbackInfoReturnable<Boolean> cir
    ) {
        if (cir.getReturnValueZ() && OxideWorldOcclusion.isEntityOccluded(entity, camX, camY, camZ)) {
            cir.setReturnValue(Boolean.FALSE);
        }
    }
}
