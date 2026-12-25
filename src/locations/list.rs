use crate::profiles::feed::Route;
pub const PAGE: usize = 5;
pub fn visible(
    routes: &[Route],
    search: &str,
    page: usize,
    favorites: bool,
) -> (usize, Vec<usize>) {
    let filter = search.trim().to_lowercase();
    let matches = || {
        routes.iter().enumerate().filter(|(_, r)| {
            (!favorites || r.favorite)
                && (filter.is_empty()
                    || r.name().to_lowercase().contains(&filter)
                    || r.protocol.to_lowercase().contains(&filter))
        })
    };
    let n = matches().count();
    let offset = page.min(n.saturating_sub(1) / PAGE) * PAGE;
    (
        n,
        matches().skip(offset).take(PAGE).map(|(i, _)| i).collect(),
    )
}

#[test]
fn bounded_results() {
    use crate::profiles::feed::Profile;
    let profile = Profile::parse(&"hy2://fixture@127.0.0.1:19000#London\n".repeat(2001)).unwrap();
    let (n, window) = visible(&profile.routes, "LOndon", 400, false);
    assert_eq!(n, 2001);
    assert_eq!(window, vec![2000]);
    assert!(
        visible(&profile.routes, "not here", 400, false)
            .1
            .is_empty()
    );
    assert_eq!(
        visible(&profile.routes, "", 0, false).1,
        vec![0, 1, 2, 3, 4]
    );
    assert_eq!(
        visible(&profile.routes, "", usize::MAX, false).1,
        vec![2000]
    );
}
