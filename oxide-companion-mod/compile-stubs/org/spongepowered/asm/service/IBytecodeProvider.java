package org.spongepowered.asm.service;

import java.io.IOException;
import org.objectweb.asm.tree.ClassNode;

public interface IBytecodeProvider {
    ClassNode getClassNode(String name) throws ClassNotFoundException, IOException;
    ClassNode getClassNode(String name, boolean runTransformers) throws ClassNotFoundException, IOException;
}
