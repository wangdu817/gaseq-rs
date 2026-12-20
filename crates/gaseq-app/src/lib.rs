use gaseq_domain::{
    BackendFactory, Budget, Catalog, Chemistry, Error, ErrorKind, FeedState, MixtureState,
    ProductSet, SolveControl, SolverPolicy, Target, ThermoBackend,
};

pub fn solve_smoke_point(
    backend: &mut dyn ThermoBackend,
    feed: &FeedState,
    products: &ProductSet,
    target: impl FnOnce(&MixtureState) -> Target,
) -> Result<(MixtureState, MixtureState), Error> {
    let initial = backend.evaluate(feed)?;
    backend.prepare(products, &initial.element_kmol)?;
    let final_state = backend.solve_pair(
        &target(&initial),
        &initial,
        &Chemistry::Equilibrium,
        &SolveControl {
            budget: Budget {
                max_evaluations: 1,
                max_milliseconds: 0,
            },
            cancelled: &|| false,
        },
    )?;
    Ok((initial, final_state))
}

pub fn open_smoke_session(
    factory: &dyn BackendFactory,
    catalog: &Catalog,
) -> Result<Box<dyn ThermoBackend>, Error> {
    if !factory
        .capabilities()
        .state_pairs
        .iter()
        .any(|pair| matches!(pair, gaseq_domain::StatePair::Hp))
    {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "smoke session requires HP",
        ));
    }
    factory.open(
        catalog,
        SolverPolicy {
            relative_tolerance: 1e-10,
            max_steps: 1000,
            max_iterations: 100,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gaseq_domain::*;
    use std::cell::Cell;

    struct MockFactory(Cell<u32>);
    struct MockBackend;

    impl BackendFactory for MockFactory {
        fn identity(&self) -> Result<BackendIdentity, Error> {
            Ok(BackendIdentity {
                version: "mock".into(),
                git_commit: "mock".into(),
            })
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities {
                schema_version: 1,
                equations_of_state: vec![Eos::IdealGas],
                state_pairs: vec![StatePair::Hp],
            }
        }
        fn open(&self, _: &Catalog, policy: SolverPolicy) -> Result<Box<dyn ThermoBackend>, Error> {
            assert_eq!(policy.max_steps, 1000);
            self.0.set(self.0.get() + 1);
            Ok(Box::new(MockBackend))
        }
    }

    impl ThermoBackend for MockBackend {
        fn evaluate(&mut self, _: &FeedState) -> Result<MixtureState, Error> {
            Err(Error::new(ErrorKind::DataMismatch, "mock feed error"))
        }
        fn prepare(&mut self, _: &ProductSet, _: &Inventory) -> Result<(), Error> {
            panic!("prepare must follow successful evaluation");
        }
        fn solve_pair(
            &mut self,
            _: &Target,
            _: &MixtureState,
            _: &Chemistry,
            _: &SolveControl<'_>,
        ) -> Result<MixtureState, Error> {
            panic!("solve must follow successful preparation");
        }
    }

    #[test]
    fn injected_backend_preserves_typed_error_and_stops_before_prepare() {
        let temperature = Temperature::new(300.0).unwrap();
        let pressure = Pressure::new(101325.0).unwrap();
        let factory = MockFactory(Cell::new(0));
        let catalog = Catalog {
            id: "mock".into(),
            hash: "mock".into(),
            dependencies: vec![],
            species: vec![],
            eos: Eos::IdealGas,
            bounds: (temperature, temperature),
        };
        let mut backend = open_smoke_session(&factory, &catalog).unwrap();
        let feed = FeedState {
            temperature,
            pressure,
            phases: vec![],
            streams: vec![],
            initial_velocity: None,
        };
        let products = ProductSet {
            gas_phase: "mock".into(),
            selection: Selection::All,
            condensed_candidates: vec![],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        };
        let result = solve_smoke_point(backend.as_mut(), &feed, &products, |_| {
            Target::Tp(temperature, pressure)
        });
        assert_eq!(result.unwrap_err().kind, ErrorKind::DataMismatch);
        assert_eq!(factory.0.get(), 1);
    }
}
