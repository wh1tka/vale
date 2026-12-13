use std::fmt::Write;
// Generate 6 separately UV-mapped faces for each body part and its overlay.
// One texture pixel is 8 CSS pixels. The CSS variable holds a local data URL.
pub fn model(slim: bool) -> String {
    let mut html = String::new();
    let a = if slim { 3 } else { 4 };
    for (x, y, w, h, d, uv, coat) in [
        (0, 4, 8, 8, 8, (0, 0), (32, 0)),
        (0, 14, 8, 12, 4, (16, 16), (16, 32)),
        (-8 - a, 14, a, 12, 4, (40, 16), (40, 32)),
        (8 + a, 14, a, 12, 4, (32, 48), (48, 48)),
        (-4, 26, 4, 12, 4, (0, 16), (0, 32)),
        (4, 26, 4, 12, 4, (16, 48), (0, 48)),
    ] {
        for (layer, (u, v)) in [uv, coat].into_iter().enumerate() {
            let scale = if layer == 0 {
                1.
            } else if h == 8 {
                1.125
            } else {
                1.05
            };
            let _=write!(html,"<div class='limb layer{layer}' style='transform:translate({}px,{}px) scale3d({scale},{scale},{scale})'>",x*4+64,y*8);
            for (angle, width, height, z, s, t) in [
                ("Y(0deg)", w, h, d, u + d, v + d),
                ("Y(-90deg)", d, h, w, u, v + d),
                ("Y(90deg)", d, h, w, u + d + w, v + d),
                ("Y(180deg)", w, h, d, u + 2 * d + w, v + d),
                ("X(90deg)", w, d, h, u + d, v),
                ("X(-90deg)", w, d, h, u + d + w, v),
            ] {
                let _=write!(html,"<i style='width:{}px;height:{}px;transform:translate(-50%,-50%) rotate{} translateZ({}px);background-position:-{}px -{}px'></i>",width*8,height*8,angle,z*4,s*8,t*8);
            }
            html.push_str("</div>");
        }
    }
    html
}
