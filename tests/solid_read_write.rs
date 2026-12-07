//! The BRep reader must ignore bytes past its own payload — that is what lets the
//! color trailer live there.

use cadrum::{Color, DVec3, Solid, Step, StepHealing, Unit, WriteAssembly};

fn test_box() -> Vec<Solid> {
	vec![Solid::cube(DVec3::ZERO, DVec3::ONE)]
}

#[test]
fn read_brep_with_trailing_garbage() {
	let shape = test_box();

	// Write valid BRep binary
	let mut buf = Vec::new();
	cadrum::Solid::write_brep(&shape, &mut buf).expect("write_brep should succeed");
	let brep_len = buf.len();
	assert!(brep_len > 0);

	// Append 1 KB of garbage
	buf.extend_from_slice(&[0xAB; 1024]);
	assert_eq!(buf.len(), brep_len + 1024);

	// Read back — should succeed despite trailing garbage
	let result = cadrum::Solid::read_brep(&mut buf.as_slice());
	match &result {
		Ok(solids) => {
			assert!(!solids.is_empty(), "should read at least one solid");
			let vol = solids[0].volume();
			assert!((vol - 1.0).abs() < 1e-6, "unit box volume should be ~1.0, got {}", vol);
			println!("BINARY: OK — read {} solid(s), volume={:.6}, brep_len={}, total={}", solids.len(), vol, brep_len, brep_len + 1024);
		}
		Err(e) => {
			println!("FAILED — {:?} (brep_len={}, total={})", e, brep_len, brep_len + 1024);
			panic!("read_brep failed with trailing garbage: {:?}", e);
		}
	}
}

#[test]
fn step_color_lossless() {
	// Color space policy: STEP and Color share one color space, so a round trip changes no bit.
	let colors = [Color::from("#336699"), Color::from("#f00"), Color { r: 0.0123457, g: 0.7654321, b: 0.03 }];
	let solids: Vec<Solid> = colors.iter().enumerate().map(|(i, &c)| Solid::cube(DVec3::splat(2.0 * i as f64), DVec3::splat(2.0 * i as f64 + 1.0)).color(c)).collect();
	let mut buf = Vec::new();
	Solid::write_step(&solids, &mut buf, Default::default()).unwrap();
	// STEP wraps long lines, so an entity's values may span two lines.
	let text = String::from_utf8_lossy(&buf).replace(['\r', '\n'], "");
	let written: Vec<Color> = text
		.split("COLOUR_RGB('',")
		.skip(1)
		.map(|rest| {
			let v: Vec<f32> = rest[..rest.find(')').unwrap()].split(',').map(|x| x.trim().parse().unwrap()).collect();
			Color { r: v[0], g: v[1], b: v[2] }
		})
		.collect();
	assert_eq!(written, [colors[0], colors[2]], "COLOUR_RGB holds Color unconverted; #f00 is pre-defined");
	let read = Solid::read_step(&mut buf.as_slice(), Default::default()).unwrap();
	let got: Vec<Color> = read.iter().map(|s| s.colormap()[&s.id()]).collect();
	assert_eq!(got, colors);
}

fn write(solids: &[Solid], step: Step) -> Vec<u8> {
	let mut buf = Vec::new();
	Solid::write_step(solids, &mut buf, step).unwrap();
	buf
}

#[test]
fn step_shallow_solids_share_one_definition() {
	let lead = Solid::cylinder(0.2, DVec3::Z).color("#c0c0c0");
	let leads: Vec<Solid> = (0..16).map(|i| lead.shallow().translate(DVec3::X * i as f64)).collect();

	let assembly = write(&leads, Step::default());
	let text = String::from_utf8_lossy(&assembly);
	assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 1, "one definition for all instances");
	assert_eq!(text.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 16, "one placement per instance");
	assert_eq!(text.matches("STYLED_ITEM(").count(), 1, "the shared definition is styled once");

	let flat = write(&leads, Step { assembly: WriteAssembly::Off, ..Default::default() });
	assert_eq!(String::from_utf8_lossy(&flat).matches("MANIFOLD_SOLID_BREP(").count(), 16);
	assert!(assembly.len() * 3 < flat.len(), "assembly {} vs flat {}", assembly.len(), flat.len());

	let read = Solid::read_step(&mut assembly.as_slice(), Default::default()).unwrap();
	assert_eq!(read.len(), 16);
	assert!(read.iter().all(|s| s.id() == read[0].id()), "instancing survives the round trip");
	assert!(read.iter().all(|s| s.colormap().get(&s.id()) == Some(&Color::from("#c0c0c0"))));
	let mut xs: Vec<f64> = read.iter().map(|s| s.center().x).collect();
	xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
	assert!(xs.iter().enumerate().all(|(i, x)| (x - i as f64).abs() < 1e-9), "placements survive: {xs:?}");
}

#[test]
fn step_single_solid_stays_flat_by_default() {
	let buf = write(&test_box(), Step::default());
	assert_eq!(String::from_utf8_lossy(&buf).matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 0);
}

#[test]
fn step_unit_is_attached_on_write_and_converted_on_read() {
	let solids = vec![Solid::cube(DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0))];
	let size = |unit: Unit, buf: &[u8]| Solid::read_step(&mut &*buf, Step { unit, ..Default::default() }).unwrap()[0].bounding_box()[1];
	// bounding_box pads each side by 1e-7 whatever the scale.
	let near = |a: DVec3, b: DVec3| (a - b).length() < 1e-6 + 1e-9 * b.length();

	let metres = write(&solids, Step { unit: Unit::Meter, ..Default::default() });
	let text = String::from_utf8_lossy(&metres).replace(['\r', '\n'], "");
	assert!(text.contains("SI_UNIT($,.METRE.)"), "the file declares metres");
	assert!(text.contains("CARTESIAN_POINT('',(0.,0.,3.))"), "writing converts no value");

	assert!(near(size(Unit::Meter, &metres), DVec3::new(1.0, 2.0, 3.0)), "same unit: values are kept");
	assert!(near(size(Unit::Millimeter, &metres), DVec3::new(1000.0, 2000.0, 3000.0)), "metres read as millimetres");
	assert!(near(size(Unit::Centimeter, &metres), DVec3::new(100.0, 200.0, 300.0)), "metres read as centimetres");

	let inches = write(&solids, Step { unit: Unit::Inch, ..Default::default() });
	assert!(near(size(Unit::Inch, &inches), DVec3::new(1.0, 2.0, 3.0)));
	assert!(near(size(Unit::Millimeter, &inches), DVec3::new(25.4, 50.8, 76.2)), "inches read as millimetres");

	let millimetres = write(&solids, Step::default());
	assert!(near(size(Unit::Millimeter, &millimetres), DVec3::new(1.0, 2.0, 3.0)), "the default round trip is unchanged");
	assert!(near(size(Unit::Meter, &millimetres), DVec3::new(0.001, 0.002, 0.003)), "millimetres read as metres");
}

#[test]
fn step_face_names_are_written_on_their_faces() {
	// WorldView's addition: a named face's ADVANCED_FACE carries the name; the rest stay unnamed.
	let cube = Solid::cube(DVec3::ZERO, DVec3::splat(10.0));
	let ids: Vec<u64> = cube.iter_face().map(|f| f.id()).collect();
	assert_eq!(ids.len(), 6);
	let names: std::collections::HashMap<u64, String> = ids.iter().take(5).enumerate().map(|(i, &id)| (id, format!("face {i}"))).collect();
	let mut buf = Vec::new();
	Solid::write_step_named([&cube], &names, &mut buf, Default::default()).unwrap();
	let text = String::from_utf8_lossy(&buf).replace(['\r', '\n'], "");
	for i in 0..5 {
		assert_eq!(text.matches(&format!("ADVANCED_FACE('face {i}'")).count(), 1, "face {i}");
	}
	assert_eq!(text.matches("ADVANCED_FACE(''").count(), 1);
	// It still reads back as the same solid.
	let read = Solid::read_step(&mut buf.as_slice(), Default::default()).unwrap();
	assert!((read[0].volume() - 1000.0).abs() < 1e-6);
	// A name that would end early is refused.
	let bad = std::collections::HashMap::from([(ids[0], "a\0b".to_string())]);
	assert!(Solid::write_step_named([&cube], &bad, &mut Vec::new(), Default::default()).is_err());
}

#[test]
fn read_step_named_gives_back_the_names_written() {
	let cube = Solid::cube(DVec3::ZERO, DVec3::splat(10.0));
	// Five faces named, one left without; each name keyed by where its face is.
	let mut names = std::collections::HashMap::new();
	let mut at = Vec::new();
	for (i, f) in cube.iter_face().take(5).enumerate() {
		names.insert(f.id(), format!("face {i}"));
		at.push((format!("face {i}"), f.center()));
	}
	let mut buf = Vec::new();
	Solid::write_step_named([&cube], &names, &mut buf, Default::default()).unwrap();
	let (read, back, healing) = Solid::read_step_named(&mut buf.as_slice(), Default::default()).unwrap();
	assert_eq!(read.len(), 1);
	assert!(read[0].is_valid());
	assert_eq!(healing, StepHealing::default());
	assert_eq!(back.len(), 5);
	for (name, centre) in at {
		let face = read[0].iter_face().find(|f| back.get(&f.id()) == Some(&name)).unwrap_or_else(|| panic!("{name} not read"));
		assert!((face.center() - centre).length() < 1e-6, "{name} on another face");
	}
}

#[test]
fn read_step_named_says_what_it_sewed() {
	// SolveSpace writes each colour's faces loose, outside any solid (#129).
	let mut file = std::fs::File::open("steps/multicolor_solvespace.step").unwrap();
	let (read, names, healing) = Solid::read_step_named(&mut file, Default::default()).unwrap();
	assert!(healing.loose_faces > 0);
	assert_eq!(healing.sewn_solids, read.len());
	assert!(read.iter().all(Solid::is_valid));
	// Its faces carry no names, or only ones that are not empty.
	assert!(names.values().all(|n| !n.is_empty()));
	// The plain reader reads the same solids.
	let mut again = std::fs::File::open("steps/multicolor_solvespace.step").unwrap();
	assert_eq!(Solid::read_step(&mut again, Default::default()).unwrap().len(), read.len());
}

/// A 100 mm cube as a STEP file of six faces that share nothing, each drawn in
/// from its edges by `inset`, so that neighbours miss each other by it: loose,
/// or with `solid` as one solid's closed shell. Face `i` is named `side i`,
/// and `skip` leaves one out.
fn gappy_cube(inset: f64, solid: bool, skip: Option<usize>) -> Vec<u8> {
	let mut lines: Vec<String> = Vec::new();
	let mut add = |s: String| -> usize {
		lines.push(format!("#{}={s};", lines.len() + 1));
		lines.len()
	};
	let mut faces = Vec::new();
	for i in (0..6).filter(|&i| Some(i) != skip) {
		// The axis it faces along, which way, and the two it spans, right-handed about its normal.
		let (axis, out) = (i / 2, if i % 2 == 0 { 1.0 } else { -1.0 });
		let (u, v) = if out > 0.0 { ((axis + 1) % 3, (axis + 2) % 3) } else { ((axis + 2) % 3, (axis + 1) % 3) };
		let corner = |a: f64, b: f64| {
			let mut p = [0.0; 3];
			p[axis] = if out > 0.0 { 100.0 } else { 0.0 };
			p[u] = if a > 0.0 { 100.0 - inset } else { inset };
			p[v] = if b > 0.0 { 100.0 - inset } else { inset };
			p
		};
		let ring = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
		let point = |add: &mut dyn FnMut(String) -> usize, p: [f64; 3]| add(format!("CARTESIAN_POINT('',({:?},{:?},{:?}))", p[0], p[1], p[2]));
		let dir = |add: &mut dyn FnMut(String) -> usize, p: [f64; 3]| add(format!("DIRECTION('',({:?},{:?},{:?}))", p[0], p[1], p[2]));
		let points = ring.map(|p| point(&mut add, p));
		let vertices = points.map(|p| add(format!("VERTEX_POINT('',#{p})")));
		let mut edges = Vec::new();
		for k in 0..4 {
			let (a, b) = (ring[k], ring[(k + 1) % 4]);
			let d = dir(&mut add, std::array::from_fn(|j| (b[j] - a[j]).signum() * f64::from(u8::from(b[j] != a[j]))));
			let vector = add(format!("VECTOR('',#{d},1.)"));
			let line = add(format!("LINE('',#{},#{vector})", points[k]));
			let edge = add(format!("EDGE_CURVE('',#{},#{},#{line},.T.)", vertices[k], vertices[(k + 1) % 4]));
			edges.push(format!("#{}", add(format!("ORIENTED_EDGE('',*,*,#{edge},.T.)"))));
		}
		let ring_loop = add(format!("EDGE_LOOP('',({}))", edges.join(",")));
		let bound = add(format!("FACE_OUTER_BOUND('',#{ring_loop},.T.)"));
		let unit = |k: usize, by: f64| std::array::from_fn(|j| if j == k { by } else { 0.0 });
		let (normal, x) = (dir(&mut add, unit(axis, out)), dir(&mut add, unit(u, 1.0)));
		let placed = add(format!("AXIS2_PLACEMENT_3D('',#{},#{normal},#{x})", points[0]));
		let plane = add(format!("PLANE('',#{placed})"));
		faces.push(format!("#{}", add(format!("ADVANCED_FACE('side {i}',(#{bound}),#{plane},.T.)"))));
	}
	let shape = if solid {
		let shell = add(format!("CLOSED_SHELL('',({}))", faces.join(",")));
		add(format!("MANIFOLD_SOLID_BREP('',#{shell})"))
	} else {
		let shells: Vec<String> = faces.iter().map(|f| format!("#{}", add(format!("OPEN_SHELL('',({f}))")))).collect();
		add(format!("SHELL_BASED_SURFACE_MODEL('',({}))", shells.join(",")))
	};
	let mm = add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
	let rad = add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
	let sr = add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
	let near = add(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{mm},'distance_accuracy_value','')"));
	let context = add(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{near}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('',''))"));
	let kind = if solid { "ADVANCED_BREP_SHAPE_REPRESENTATION" } else { "MANIFOLD_SURFACE_SHAPE_REPRESENTATION" };
	let shown = add(format!("{kind}('',(#{shape}),#{context})"));
	let app = add("APPLICATION_CONTEXT('automotive design')".into());
	let product_context = add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
	let product = add(format!("PRODUCT('cube','cube','',(#{product_context}))"));
	let formation = add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
	let design = add(format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
	let definition = add(format!("PRODUCT_DEFINITION('design','',#{formation},#{design})"));
	let its_shape = add(format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
	add(format!("SHAPE_DEFINITION_REPRESENTATION(#{its_shape},#{shown})"));
	format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('cube','2026-12-07T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n", lines.join("\n")).into_bytes()
}

#[test]
fn read_step_healed_sews_loose_faces_across_their_gaps() {
	let file = gappy_cube(0.05, false, None);
	// A plain read leaves them apart.
	let (read, _, _) = Solid::read_step_named(&mut file.as_slice(), Default::default()).unwrap();
	assert!(!(read.len() == 1 && read[0].is_valid()));
	let (read, names, healing) = Solid::read_step_healed(&mut file.as_slice(), Default::default(), 0.5).unwrap();
	assert_eq!(read.len(), 1, "{healing:?}");
	assert!(read[0].is_valid());
	assert!((read[0].volume() - 1e6).abs() < 2e3, "{}", read[0].volume());
	assert_eq!((healing.loose_faces, healing.sewn_solids, healing.gaps, healing.open_edges), (6, 1, 12, 0));
	// No wider than it took: the gaps are 0.05 to 0.1 mm.
	assert!((0.05..0.2).contains(&healing.gap), "{}", healing.gap);
	// Each face keeps its name.
	let mut seen: Vec<&String> = read[0].iter_face().map(|f| &names[&f.id()]).collect();
	seen.sort();
	assert_eq!(seen, ["side 0", "side 1", "side 2", "side 3", "side 4", "side 5"]);
}

#[test]
fn read_step_healed_closes_a_solid_whose_faces_do_not_meet() {
	let file = gappy_cube(0.05, true, None);
	let (read, _, _) = Solid::read_step_named(&mut file.as_slice(), Default::default()).unwrap();
	assert!(read.is_empty()); // the reader takes it apart
	let (read, names, healing) = Solid::read_step_healed(&mut file.as_slice(), Default::default(), 0.5).unwrap();
	assert_eq!(read.len(), 1);
	assert!(read[0].is_valid(), "{healing:?}");
	assert!((read[0].volume() - 1e6).abs() < 2e3, "{}", read[0].volume());
	assert_eq!((healing.loose_faces, healing.gaps, healing.open_edges), (6, 12, 0));
	assert_eq!(read[0].iter_face().filter(|f| names.contains_key(&f.id())).count(), 6);
}

#[test]
fn read_step_healed_counts_what_stays_open() {
	// A side missing: no sewing closes it.
	let file = gappy_cube(0.05, false, Some(0));
	let (read, _, healing) = Solid::read_step_healed(&mut file.as_slice(), Default::default(), 0.5).unwrap();
	assert_eq!((healing.loose_faces, healing.open_edges), (5, 4), "{healing:?}");
	assert!(read.iter().all(|s| !s.is_valid()));
	// Gaps wider than the tolerance stay.
	let file = gappy_cube(2.0, false, None);
	let (_, _, healing) = Solid::read_step_healed(&mut file.as_slice(), Default::default(), 0.5).unwrap();
	assert_eq!((healing.gaps, healing.open_edges), (0, 24), "{healing:?}");
	// A sound file needs nothing and reads the same.
	let cube = Solid::cube(DVec3::ZERO, DVec3::splat(10.0));
	let mut buf = Vec::new();
	Solid::write_step([&cube], &mut buf, Default::default()).unwrap();
	let (read, _, healing) = Solid::read_step_healed(&mut buf.as_slice(), Default::default(), 0.5).unwrap();
	assert_eq!((read.len(), healing), (1, StepHealing::default()));
}
