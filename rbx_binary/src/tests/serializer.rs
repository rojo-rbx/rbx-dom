use rbx_dom_weak::{
    types::{
        Attributes, BrickColor, CFrame, Color3, Color3uint8, Enum, Font, Ref, Region3,
        SharedString, UDim, Variant, Vector3,
    },
    InstanceBuilder, WeakDom,
};

use crate::{text_deserializer::DecodedModel, to_writer, Deserializer, Serializer};

/// A basic test to make sure we can serialize the simplest instance: a Folder.
#[test]
fn just_folder() {
    let tree = WeakDom::new(InstanceBuilder::new("Folder"));
    let mut buffer = Vec::new();

    to_writer(&mut buffer, &tree, &[tree.root_ref()]).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

/// Ensures that a tree containing some instances with a value and others
/// without will correctly fall back to (some) default value.
#[test]
fn partially_present() {
    let tree = WeakDom::new(InstanceBuilder::new("Folder").with_children(vec![
        // This instance's `Value` property should be preserved.
        InstanceBuilder::new("StringValue").with_property("Value", "Hello"),
        // This instance's `Value` property should be the empty string.
        InstanceBuilder::new("StringValue"),
    ]));

    let root_refs = tree.root().children();

    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, root_refs).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn missing_properties_use_class_defaults_before_type_fallbacks() {
    use rbx_dom_weak::{types::NetAssetRef, Ustr};

    let database = rbx_reflection_database::get().unwrap();
    let class = &database.classes["Part"];
    let mut populated = InstanceBuilder::new("Part").with_name("Populated");
    let properties = [
        ("Size", Variant::Vector3(Vector3::new(6.0, 7.0, 8.0))),
        ("CanCollide", Variant::Bool(false)),
        (
            "CustomVector",
            Variant::Vector3(Vector3::new(1.0, 2.0, 3.0)),
        ),
        ("CustomBool", Variant::Bool(true)),
    ];
    for (name, value) in &properties {
        populated = populated.with_property(*name, value.clone());
    }

    // Exercise missing values on both sides of the first explicit value.
    let tree = WeakDom::new(InstanceBuilder::new("Folder").with_children([
        InstanceBuilder::new("Part").with_name("Missing"),
        populated.with_property("CustomAsset", NetAssetRef::new(vec![1, 2, 3])),
        InstanceBuilder::new("Part").with_name("Trailing"),
    ]));
    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, tree.root().children()).unwrap();
    let decoded = crate::from_reader(buffer.as_slice()).unwrap();

    assert_eq!(decoded.root().children().len(), 3);
    // An unknown NetAssetRef property decodes as SharedString because both
    // share a binary type and there is no reflection descriptor to distinguish them.
    for &id in decoded.root().children() {
        let part = decoded.get_by_ref(id).unwrap();
        if part.name == "Populated" {
            assert_eq!(
                part.properties[&Ustr::from("CustomAsset")],
                Variant::SharedString(SharedString::new(vec![1, 2, 3]))
            );
            for (name, value) in &properties {
                assert_eq!(&part.properties[&Ustr::from(*name)], value, "{name}");
            }
        } else {
            assert!(part.name == "Missing" || part.name == "Trailing");
            assert_eq!(
                part.properties[&Ustr::from("CustomAsset")],
                Variant::SharedString(SharedString::new(Vec::new()))
            );
            for name in ["Size", "CanCollide"] {
                let expected = database.find_default_property(class, name).unwrap();
                assert_eq!(&part.properties[&Ustr::from(name)], expected, "{name}");
            }
            assert_eq!(
                part.properties[&Ustr::from("CustomBool")],
                Variant::Bool(false)
            );
            assert_eq!(
                part.properties[&Ustr::from("CustomVector")],
                Variant::Vector3(Vector3::new(0.0, 0.0, 0.0))
            );
        }
    }
}

/// Ensures that unknown properties get serialized on instances.
#[test]
fn unknown_property() {
    let tree =
        WeakDom::new(InstanceBuilder::new("Folder").with_property("WILL_NEVER_EXIST", "Hi, mom!"));

    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, &[tree.root_ref()]).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

/// Ensures that serializing a tree with an unimplemented property type returns
/// an error instead of panicking.
///
/// This test will need to be updated once we implement the type used here.
#[test]
fn unimplemented_type_known_property() {
    let tree = WeakDom::new(InstanceBuilder::new("UIListLayout").with_property(
        "Padding",
        Region3::new(Vector3::new(0.0, 0.0, 50.0), Vector3::new(0.0, 0.0, 50.0)),
    ));

    let mut buffer = Vec::new();
    let result = to_writer(&mut buffer, &tree, &[tree.root_ref()]);

    assert!(result.is_err());
}

/// Ensures that serializing a tree with an unimplemented property type AND an
/// unknown property descriptor returns an error instead of panicking.
///
/// Because rbx_binary has additional logic for falling back to values with no
/// known property descriptor, we should make sure that logic works.
///
/// This test will need to be updated once we implement the type used here.
#[test]
fn unimplemented_type_unknown_property() {
    let tree = WeakDom::new(InstanceBuilder::new("Folder").with_property(
        "WILL_NEVER_EXIST",
        Region3::new(Vector3::new(0.0, 0.0, 50.0), Vector3::new(0.0, 0.0, 50.0)),
    ));

    let mut buffer = Vec::new();
    let result = to_writer(&mut buffer, &tree, &[tree.root_ref()]);

    assert!(result.is_err());
}

/// Ensures that the serializer returns an error instead of panicking if we give
/// it an ID not present in the tree.
#[test]
fn unknown_id() {
    let tree = WeakDom::new(InstanceBuilder::new("Folder"));

    let mut buffer = Vec::new();
    let result = to_writer(&mut buffer, &tree, &[Ref::new()]);

    assert!(result.is_err());
}

#[test]
fn migrated_properties() {
    let tree = WeakDom::new(InstanceBuilder::new("Folder").with_children([
        InstanceBuilder::new("ScreenGui").with_property("ScreenInsets", Enum::from_u32(0)),
        InstanceBuilder::new("ScreenGui").with_property("IgnoreGuiInset", true),
        InstanceBuilder::new("Part").with_property("Color", Color3::new(1.0, 1.0, 1.0)),
        InstanceBuilder::new("Part").with_property("BrickColor", BrickColor::Alder),
        InstanceBuilder::new("Part").with_property("brickColor", BrickColor::Alder),
        InstanceBuilder::new("TextLabel").with_property("FontFace", Font::default()),
        InstanceBuilder::new("TextLabel").with_property("Font", Enum::from_u32(8)),
    ]));

    let mut buffer = Vec::new();

    to_writer(&mut buffer, &tree, &[tree.root_ref()]).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn one_to_many_migrated_properties() {
    let tree = WeakDom::new(
        InstanceBuilder::new("UICorner").with_property("CornerRadius", UDim::new(0.5, 12)),
    );

    let mut buffer = Vec::new();
    Serializer::new()
        .serialize(&mut buffer, &tree, &[tree.root_ref()])
        .expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn one_to_many_migrated_properties_deserialize() {
    let tree = WeakDom::new(
        InstanceBuilder::new("UICorner").with_property("CornerRadius", UDim::new(0.5, 12)),
    );

    let mut buffer = Vec::new();
    Serializer::new()
        .serialize(&mut buffer, &tree, &[tree.root_ref()])
        .expect("failed to encode model");

    let decoded = Deserializer::new()
        .deserialize(buffer.as_slice())
        .expect("failed to decode model");

    let ui_corner = decoded
        .get_by_ref(decoded.root().children()[0])
        .expect("missing UICorner");
    let expected = Variant::UDim(UDim::new(0.5, 12));

    for property_name in [
        "BottomLeftRadius",
        "BottomRightRadius",
        "TopLeftRadius",
        "TopRightRadius",
    ] {
        assert_eq!(
            ui_corner.properties.get(&property_name.into()),
            Some(&expected),
            "{property_name} should receive the migrated CornerRadius value",
        );
    }
    assert!(!ui_corner.properties.contains_key(&"CornerRadius".into()));
}

#[test]
fn one_to_many_migrated_properties_preserve_explicit_targets() {
    let migrated = UDim::new(0.5, 12);
    let explicit = UDim::new(0.25, 4);
    let tree = WeakDom::new(
        InstanceBuilder::new("UICorner")
            .with_property("CornerRadius", migrated)
            .with_property("BottomLeftRadius", explicit),
    );

    let mut buffer = Vec::new();
    Serializer::new()
        .serialize(&mut buffer, &tree, &[tree.root_ref()])
        .expect("failed to encode model");

    let decoded = Deserializer::new()
        .deserialize(buffer.as_slice())
        .expect("failed to decode model");

    let ui_corner = decoded
        .get_by_ref(decoded.root().children()[0])
        .expect("missing UICorner");

    assert_eq!(
        ui_corner.properties.get(&"BottomLeftRadius".into()),
        Some(&Variant::UDim(explicit)),
    );

    for property_name in ["BottomRightRadius", "TopLeftRadius", "TopRightRadius"] {
        assert_eq!(
            ui_corner.properties.get(&property_name.into()),
            Some(&Variant::UDim(migrated)),
            "{property_name} should receive the migrated CornerRadius value",
        );
    }

    assert!(!ui_corner.properties.contains_key(&"CornerRadius".into()));
}

/// Ensures that only one name for each logical property is serialized to a
/// file. Here, we use BasePart.Size and BasePart.size, which alias and both
/// serialize to BasePart.size.
///
/// For fun, we also have a part with no size property at all. It should default
/// to (4.0, 1.2, 2.0), a relic of Roblox's distant past.
#[test]
fn logical_properties_basepart_size() {
    let tree = WeakDom::new(
        InstanceBuilder::new("Folder")
            .with_child(
                InstanceBuilder::new("Part").with_property("Size", Vector3::new(1.0, 2.0, 3.0)),
            )
            .with_child(
                InstanceBuilder::new("Part").with_property("size", Vector3::new(4.0, 5.0, 6.0)),
            )
            .with_child(InstanceBuilder::new("Part")),
    );

    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, tree.root().children()).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

/// Ensures that all valid combinations of color property names and
/// value types are properly handled.
#[test]
fn part_color() {
    let tree = WeakDom::new(
        InstanceBuilder::new("Folder")
            .with_child(
                InstanceBuilder::new("Part")
                    .with_property("Color3uint8", Color3::new(-0.25, 0.5, 1.2)),
            )
            .with_child(
                InstanceBuilder::new("Part")
                    .with_property("Color3uint8", Color3uint8::new(25, 86, 254)),
            )
            .with_child(
                InstanceBuilder::new("Part").with_property("Color", Color3::new(0.0, 0.5, 1.0)),
            )
            .with_child(
                InstanceBuilder::new("Part").with_property("Color", Color3uint8::new(1, 30, 100)),
            ),
    );

    let mut buf = Vec::new();
    let _ = to_writer(&mut buf, &tree, tree.root().children());

    let decoded = DecodedModel::from_reader(buf.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn default_shared_string() {
    let mut tree = WeakDom::new(InstanceBuilder::new("Folder"));
    let ref_1 = tree.insert(
        tree.root_ref(),
        InstanceBuilder::new("Model").with_property(
            // This is the first SharedString property I saw in the database
            "ModelMeshData",
            SharedString::new(b"arbitrary string".to_vec()),
        ),
    );
    let ref_2 = tree.insert(tree.root_ref(), InstanceBuilder::new("Model"));

    let mut buf = Vec::new();
    let _ = to_writer(&mut buf, &tree, &[ref_1, ref_2]);

    let decoded = DecodedModel::from_reader(buf.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

/// Roblox requires that an empty `PropertiesSerialize` (StyleRule.Properties)
/// still writes its attribute count. An empty Attributes value normally
/// serializes to nothing, so the serializer must write a `0` count in its
/// place. See https://github.com/rojo-rbx/rbx-dom/issues/639.
#[test]
fn empty_properties_serialize() {
    let tree = WeakDom::new(
        InstanceBuilder::new("StyleRule").with_property("Properties", Attributes::new()),
    );

    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, &[tree.root_ref()]).expect("failed to encode model");

    let decoded = DecodedModel::from_reader(buffer.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn does_not_serialize() {
    let default_vector3 = Vector3::new(0.0, 0.0, 0.0);
    let default_cframe = CFrame::identity();

    let root = InstanceBuilder::new("Folder").with_children([
        InstanceBuilder::new("Motor6D").with_property("ChildName", String::new()),
        InstanceBuilder::new("FaceControls").with_property("RightCheekRaiser", 0.0f32),
        InstanceBuilder::new("Motor6D").with_property("ReplicateCurrentOffset6D", default_vector3),
        InstanceBuilder::new("GuiService").with_property("MenuIsOpen", false),
        InstanceBuilder::new("PVInstance").with_property("Origin", default_cframe),
        InstanceBuilder::new("Stats").with_property("RenderCPUFrameTime", 0.0f32),
        InstanceBuilder::new("VRService").with_property("VREnabled", false),
        InstanceBuilder::new("TorsionSpringConstraint").with_property("CurrentAngle", 0.0f32),
        InstanceBuilder::new("Lighting").with_property("ShadowColor", Color3::new(0.0, 0.0, 0.0)),
        InstanceBuilder::new("BasePart").with_property("ExtentsCFrame", default_cframe),
    ]);

    let tree = WeakDom::new(root);

    let mut buf = Vec::new();
    let _ = to_writer(&mut buf, &tree, tree.root().children());

    let decoded = DecodedModel::from_reader(buf.as_slice());
    insta::assert_yaml_snapshot!(decoded);
}

#[test]
fn terrain_voxel_grid_round_trip() {
    use rbx_dom_weak::types::{AssetContentMap, BinaryString};

    let mut map = AssetContentMap::new();
    map.insert(
        "L3;0,0,0;N4".to_owned(),
        BinaryString::from(b"VXFG\x02\x00\xff".to_vec()),
    );
    map.insert("L7;0,0,0;N4".to_owned(), BinaryString::new());

    let tree = WeakDom::new(
        InstanceBuilder::new("Terrain").with_property("VoxelGridAssetContentMap", map.clone()),
    );

    let mut buffer = Vec::new();
    to_writer(&mut buffer, &tree, &[tree.root_ref()]).expect("failed to encode model");

    let decoded = Deserializer::new()
        .deserialize(buffer.as_slice())
        .expect("failed to decode model");
    let terrain = decoded
        .get_by_ref(decoded.root().children()[0])
        .expect("missing Terrain");

    assert_eq!(
        terrain.properties.get(&"VoxelGridAssetContentMap".into()),
        Some(&Variant::AssetContentMap(map)),
    );
}
