//! Optional passage links for one bounded ranked response.

mod distances;
mod neighborhood;

pub(super) use neighborhood::{neighborhoods, MIN_NEIGHBORHOOD_RESULTS};

const MAX_RESULTS: usize = 50;

pub(super) struct Candidate<'a> {
    pub vector: &'a [f32],
    pub text: &'a str,
    pub heading: Option<&'a str>,
    pub main_content: bool,
}
