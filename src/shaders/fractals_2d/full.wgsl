// Dispatcher for the full shader (all 2D formulas linked).
fn render2d(uv: vec2<f32>) -> vec4<f32> {
    let id = u.render2.w;
    if (id == 9u) { return render2d_mandelbrot(uv); }
    if (id == 10u) { return render2d_julia(uv); }
    if (id == 11u) { return render2d_burning_ship(uv); }
    return render2d_newton(uv);
}
