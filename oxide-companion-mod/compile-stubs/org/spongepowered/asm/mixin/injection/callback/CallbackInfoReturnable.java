package org.spongepowered.asm.mixin.injection.callback;

public class CallbackInfoReturnable<R> extends CallbackInfo {
    public R getReturnValue() {
        return null;
    }
    public boolean getReturnValueZ() {
        return false;
    }
    public double getReturnValueD() {
        return 0.0;
    }
    public void setReturnValue(R returnValue) {}
}
