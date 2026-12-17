use crate::parse_step;

/// A tetrahedron as a faceted solid: one face painted red, the others take the colour
/// of the solid (blue); the face on z = 0 bounded with a reversed loop.
const TETRAHEDRON: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#1=CARTESIAN_POINT('',(0.,0.,0.));
#2=CARTESIAN_POINT('',(10.,0.,0.));
#3=CARTESIAN_POINT('',(0.,20.,0.));
#4=CARTESIAN_POINT('',(0.,0.,30.));
#11=POLY_LOOP('',(#1,#2,#3));
#12=POLY_LOOP('',(#1,#2,#4));
#13=POLY_LOOP('',(#2,#3,#4));
#14=POLY_LOOP('',(#3,#1,#4));
#21=FACE_OUTER_BOUND('',#11,.F.);
#22=FACE_OUTER_BOUND('',#12,.T.);
#23=FACE_OUTER_BOUND('',#13,.T.);
#24=FACE_OUTER_BOUND('',#14,.T.);
#31=FACE('',(#21));
#32=FACE('',(#22));
#33=FACE('',(#23));
#34=FACE('',(#24));
#40=CLOSED_SHELL('',(#31,#32,#33,#34));
#41=FACETED_BREP('tetrahedron',#40);
#50=COLOUR_RGB('',1.,0.,0.);
#51=FILL_AREA_STYLE_COLOUR('',#50);
#52=FILL_AREA_STYLE('',(#51));
#53=SURFACE_STYLE_FILL_AREA(#52);
#54=SURFACE_SIDE_STYLE('',(#53));
#55=SURFACE_STYLE_USAGE(.BOTH.,#54);
#56=PRESENTATION_STYLE_ASSIGNMENT((#55));
#57=STYLED_ITEM('',(#56),#32);
#60=COLOUR_RGB('',0.,0.,1.);
#61=FILL_AREA_STYLE_COLOUR('',#60);
#62=FILL_AREA_STYLE('',(#61));
#63=SURFACE_STYLE_FILL_AREA(#62);
#64=SURFACE_SIDE_STYLE('',(#63));
#65=SURFACE_STYLE_USAGE(.BOTH.,#64);
#66=PRESENTATION_STYLE_ASSIGNMENT((#65));
#67=STYLED_ITEM('',(#66),#41);
ENDSEC;
END-ISO-10303-21;
";

#[test]
fn faceted_solids_are_read_with_their_face_colours() {
    let mesh = parse_step(TETRAHEDRON.as_bytes()).unwrap();
    assert_eq!(mesh.triangles.len(), 4);
    let size = mesh.size();
    assert!((size[0] - 10.0).abs() < 1e-4 && (size[1] - 20.0).abs() < 1e-4 && (size[2] - 30.0).abs() < 1e-4, "{size:?}");
    let red = mesh.colors.iter().filter(|c| **c == [255, 0, 0]).count();
    let blue = mesh.colors.iter().filter(|c| **c == [0, 0, 255]).count();
    assert_eq!((red, blue), (1, 3), "{:?}", mesh.colors);
    // Every face looks outwards: the reversed bound of the base turns it to -z.
    let v = |i: u32| mesh.vertices[i as usize];
    let volume: f32 = mesh
        .triangles
        .iter()
        .map(|t| {
            let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
        })
        .sum();
    assert!((volume - 1000.0).abs() < 1e-2, "{volume}");
}
