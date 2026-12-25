// Shared by the connection, profile fields and server actions.
fn layer(input: LayerInput) -> vec4<f32> {
    let field = input.params[0].y > 0.5;
    let h = max(1.0, input.size.y);
    let p = (input.p - 0.5 * input.size) / h;
    let dots = select(p, p * 1.65, field);
    var alpha = 0.0;
    for (var i = -1; i <= 1; i++) {
        let phase = input.time * 4.4 - f32(i) * 1.05;
        let pulse = 0.5 + 0.5 * cos(phase);
        let d = length(dots - vec2(f32(i)*0.58, 0.10 - 0.20*pulse));
        alpha += (1.0 - smoothstep(0.10, 0.16, d)) * (0.4 + 0.6*pulse);
    }
    let ink = mix(0.06, 1.0, input.params[0].x);
    if !field { return vec4(vec3(ink),alpha); }
    // A soft moving highlight, with no implied percentage or end point.
    let x = input.p.x / max(1.0,input.size.x);
    let wave = x - 0.5 - 0.58*sin(input.time*1.9) + 0.09*p.y;
    let pearl = 0.93 + 0.07*exp(-19.0*wave*wave);
    let cap = max(abs(p.x) - (input.size.x/h-1.0)*0.5, 0.0);
    let coverage = 1.0-smoothstep(0.5-1.0/h,0.5,length(vec2(cap,p.y)));
    return vec4(vec3(mix(pearl,ink,alpha)),coverage*input.params[0].z);
}