package org.objectweb.asm.tree;

import java.util.List;

public class ClassNode {
    public String name;
    public String superName;
    public List<FieldNode> fields;
    public List<MethodNode> methods;
}
