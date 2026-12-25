// The rim moves independently of the fixed mark and the solid black drops.
const TURN: f32 = 6.28318530718;

// One round droplet per occupied angular sector. The center is continuous
// in time and the sector boundary always falls outside its silhouette.
fn droplets(p: vec2<f32>, a: f32, t: f32, outer: f32, press: f32, aa: f32) -> f32 {
    let count = mix(23.0, 37.0, outer);
    let offset = 0.073*outer + 0.038*sin(t*0.51+outer*3.0);
    let index = floor(fract((a-offset)/TURN)*count);
    let seed = index + 47.0*outer + 5.0;
    let k = fract(seed*vec3(0.61803,0.36709,0.75488) + seed*seed*0.0327);
    let theta = (index+0.5+0.37*(k.y-0.5))*TURN/count + offset;
    let radius = 0.402+0.048*outer+0.034*(k.x-0.5)
                +0.005*sin(1.3*t+seed) + press*0.009;
    let q = p-radius*vec2(cos(theta),sin(theta));
    let size = (0.0048+0.006*k.z*k.z)*(1.0-0.23*outer);
    return step(0.28,k.y)*(1.0-smoothstep(size-aa,size+aa,length(q)));
}

fn layer(input: LayerInput) -> vec4<f32> {
    let focus = input.params[0].x;
    let live = input.params[0].y;
    let press = input.params[0].z;
    let cursor = input.params[1].xy;
    let t = input.time*0.64;
    let extent = min(input.size.x,input.size.y);
    let aa = 0.62/extent;
    let p = (input.p - 0.5*input.size)/extent;
    let r = length(p);
    let a = atan2(p.y,p.x+0.000001);
    let energy = 0.28 + 0.27*focus + 0.45*live;
    let wave = 0.57*sin(3.0*a-t) + 0.29*sin(5.0*a+1.4*t) + 0.14*cos(7.0*a-1.3*t);
    let swirl = sin(2.0*a-0.8*t+2.1*wave);
    let toward = dot(p / max(r,0.001),cursor);
    let highlight = exp(-12.0*length(p-0.32*cursor))*focus;
    let radius = 0.315+0.005*focus-0.012*press+0.005*wave*energy
                +0.006*toward-0.006*press*highlight;
    let dist = r-radius;
    let edge = smoothstep(-aa,aa,dist);
    let glint = 0.5+0.5*cos(2.0*a-1.1 + wave*0.38);
    let light = smoothstep(0.17,0.32,r);
    let glass = 0.052 + 0.035*smoothstep(-0.2,0.2,p.y)
                +light*(0.11*glint+0.20*highlight+0.08*press);
    let spot = 0.56 + 0.38*sin(a*2.0-t+0.8*wave) + 0.52*highlight;
    let rim = exp(-abs(dist)*262.0)+0.23*exp(-abs(dist)*65.0);
    let flow = dist-0.021-(0.009+0.015*energy)*wave-0.006*swirl-0.011*press;
    let wisps = exp(-abs(flow)*106.0) + 0.56*exp(-abs(flow+0.012*swirl)*180.0)
                +0.38*exp(-abs(flow-0.015*cos(4.0*a-t))*140.0);
    let bloom = exp(-abs(flow)*36.0);
    let phi = 0.16*t+wave*0.13;
    let spin = mat2x2<f32>(cos(phi),sin(phi),-sin(phi),cos(phi))*p;
    let art = zgx_rings(0.5+spin*(1.0+0.065*wave)).r;
    let rays = art*0.31*smoothstep(0.317,0.35,r)*(1.0-smoothstep(0.35,0.424,r));
    let glow = (wisps+0.48*bloom)*(0.58+0.42*spot);
    let outer = 0.095+(0.47+0.41*energy)*glow+rays+0.125*light*glint;
    let shadow = 0.48*exp(-abs(dist)*23.0)+0.38*exp(-abs(dist)*65.0);
    let exterior = min(1.0,shadow + energy*(rays+glow+0.23*bloom));
    var opacity = mix(1.0,exterior*(1.0-smoothstep(0.42,0.49,r)),edge);
    let ring = (0.74+0.26*spot)*rim*(0.68+0.25*focus+0.28*live);
    var value = clamp(mix(glass,outer,edge)+ring,0.0,1.0);
    if r > 0.341 && r < 0.512 {
        for(var i=0; i<2; i++) {
            let drop = droplets(p,a,t,f32(i),press,aa);
            let behind = opacity*(1.0-drop);
            opacity = behind+drop;
            value = value*behind/max(0.00001,opacity);
        }
    }
    return vec4(vec3(value),opacity);
}
