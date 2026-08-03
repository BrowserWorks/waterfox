use std::cell::OnceCell;

use crate::flatbuffers::containers::hash_map::HashMapView;
use crate::flatbuffers::unsafe_tools::VerifiedFlatbufferMemory;
use crate::request::{self, Request};

#[cfg(feature = "single-thread")]
pub(crate) type FilterDataContextRef = std::rc::Rc<FilterDataContext>;
#[cfg(not(feature = "single-thread"))]
pub(crate) type FilterDataContextRef = std::sync::Arc<FilterDataContext>;

// The struct is used to store the flatbuffer and supporting data
// for both network filter and cosmetic filters.
// Supposed to be stored via FilterDataContextRef to avoid copying the data.
pub(crate) struct FilterDataContext {
    pub(crate) memory: VerifiedFlatbufferMemory,
    pub(crate) debug: bool,
}

impl FilterDataContext {
    pub(crate) fn new(memory: VerifiedFlatbufferMemory) -> FilterDataContextRef {
        let debug = memory.root().debug();
        FilterDataContextRef::new(Self { memory, debug })
    }

    /// IDs of the hostname's suffixes among the engine's `$domain=` and `$to=` domains, or `None`
    /// if the hostname is empty.
    pub(crate) fn resolve_domain_ids(&self, hostname: &str) -> Option<Vec<DomainId>> {
        if hostname.is_empty() {
            return None;
        }
        let root = self.memory.root();
        let domains = HashMapView::<&str, DomainId, _, _>::new(
            root.unique_domains_index(),
            root.unique_domains_values(),
        );
        let suffixes = request::hostname_suffixes(hostname);
        Some(suffixes.filter_map(|suffix| domains.get(suffix)).collect())
    }
}

/// Index of a domain among the engine's unique `$domain=` and `$to=` domains.
pub(crate) type DomainId = u32;

/// A [`Request`] being checked by one engine. The context resolves and caches the source and
/// destination domain IDs separately, the first time a filter needs each set.
pub(crate) struct RequestContext<'a> {
    pub(crate) request: &'a Request,
    filter_data_context: &'a FilterDataContext,
    source_ids: OnceCell<Option<Vec<DomainId>>>,
    destination_ids: OnceCell<Option<Vec<DomainId>>>,
}

impl<'a> RequestContext<'a> {
    pub(crate) fn new(filter_data_context: &'a FilterDataContext, request: &'a Request) -> Self {
        Self {
            request,
            filter_data_context,
            source_ids: OnceCell::new(),
            destination_ids: OnceCell::new(),
        }
    }

    /// `None` if the request has no source hostname.
    #[inline]
    pub(crate) fn source_domain_ids(&self) -> Option<&[DomainId]> {
        self.source_ids
            .get_or_init(|| {
                self.filter_data_context
                    .resolve_domain_ids(&self.request.source_hostname)
            })
            .as_deref()
    }

    /// `None` if the request has no hostname.
    #[inline]
    pub(crate) fn destination_domain_ids(&self) -> Option<&[DomainId]> {
        self.destination_ids
            .get_or_init(|| {
                self.filter_data_context
                    .resolve_domain_ids(&self.request.hostname)
            })
            .as_deref()
    }
}
