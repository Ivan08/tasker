mod services;
mod startup;
use crate::work::Outcome;
use std::io;
mod model;
pub use model::*;

impl Request {
    pub fn run(self) -> Outcome {
        match self.execute() {
            Ok(result) => result,
            Err(e) => Outcome::Report(
                self.scope.label().into(),
                e.to_string().lines().map(String::from).collect(),
            ),
        }
    }
    fn execute(&self) -> io::Result<Outcome> {
        let scope = self.scope;
        if let Some((action, id)) = &self.change {
            if *action == Action::Log {
                return services::journal(scope, id);
            }
            if scope == Scope::Startup {
                startup::apply(id, *action)?
            } else {
                services::apply(scope, id, *action)?
            }
        }
        let entries = if scope == Scope::Startup {
            startup::list()?
        } else {
            services::list(scope)?
        };
        Ok(Outcome::Manager(List {
            scope,
            entries,
            query: self.query.clone(),
        }))
    }
}
