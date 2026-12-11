//! Feature-operator registration for enrichment candidates.
//!
//! This is the registry shape, not a search: an operator declares a name, the column types it
//! reads and the type it writes, and a [`OperatorRegistry`] enumerates the operators that can
//! consume a given column. Nothing here scores a candidate, expands a chain or selects one - a
//! caller asks what is typed-compatible with a column and decides itself.

use std::collections::BTreeMap;
use std::fmt;

/// The type of one column an operator reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColumnType {
    /// A real number.
    Number,
    /// A whole number.
    Integer,
    /// A boolean.
    Boolean,
    /// Free text.
    Text,
    /// A timestamp in seconds since the Unix epoch.
    Timestamp,
    /// A finite category label.
    Category,
}

impl ColumnType {
    /// The stable name, as it appears in a candidate listing.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnType::Number => "number",
            ColumnType::Integer => "integer",
            ColumnType::Boolean => "boolean",
            ColumnType::Text => "text",
            ColumnType::Timestamp => "timestamp",
            ColumnType::Category => "category",
        }
    }
}

impl fmt::Display for ColumnType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A feature operator: what it is called, what it reads, and what it writes.
pub trait FeatureOperator: Send + Sync {
    /// The operator's name; unique inside a registry.
    fn name(&self) -> &str;
    /// The column types it reads, in order.
    fn inputs(&self) -> &[ColumnType];
    /// The column type it writes.
    fn output(&self) -> ColumnType;
}

/// The registration record of an operator: its name, its input types and its output type.
///
/// It carries no computation. Implementations that actually transform a column implement
/// [`FeatureOperator`] themselves; this is what a caller registers to describe one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorDecl {
    name: String,
    inputs: Vec<ColumnType>,
    output: ColumnType,
}

impl OperatorDecl {
    /// Declare an operator. `inputs` is the ordered signature it can consume.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        inputs: impl Into<Vec<ColumnType>>,
        output: ColumnType,
    ) -> Self {
        OperatorDecl {
            name: name.into(),
            inputs: inputs.into(),
            output,
        }
    }
}

impl FeatureOperator for OperatorDecl {
    fn name(&self) -> &str {
        &self.name
    }
    fn inputs(&self) -> &[ColumnType] {
        &self.inputs
    }
    fn output(&self) -> ColumnType {
        self.output
    }
}

/// One enrichment candidate: an operator that can consume a column, and what it would produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Candidate<'a> {
    /// The operator's name.
    pub operator: &'a str,
    /// The column type the operator would produce.
    pub output: ColumnType,
}

/// Why a registration was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// An operator with this name is already registered.
    Duplicate(String),
    /// The operator declared no inputs, so no column can ever be a candidate for it.
    NoInputs(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::Duplicate(name) => write!(f, "operator `{name}` is already registered"),
            RegistryError::NoInputs(name) => {
                write!(
                    f,
                    "operator `{name}` reads no column, so it has no candidates"
                )
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Operators by name.
///
/// Registration is typed by the operator's own signature and enumeration is deterministic: the
/// store is ordered by name, so the candidates for a column come out in the same order whatever
/// order the operators were registered in.
#[derive(Default)]
pub struct OperatorRegistry {
    ops: BTreeMap<String, Box<dyn FeatureOperator>>,
}

impl fmt::Debug for OperatorRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OperatorRegistry")
            .field("operators", &self.ops.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl OperatorRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an operator.
    ///
    /// # Errors
    /// [`RegistryError::Duplicate`] when the name is taken, [`RegistryError::NoInputs`] when the
    /// operator declares no input column.
    pub fn register(&mut self, op: impl FeatureOperator + 'static) -> Result<(), RegistryError> {
        if op.inputs().is_empty() {
            return Err(RegistryError::NoInputs(op.name().to_string()));
        }
        if self.ops.contains_key(op.name()) {
            return Err(RegistryError::Duplicate(op.name().to_string()));
        }
        self.ops.insert(op.name().to_string(), Box::new(op));
        Ok(())
    }

    /// How many operators are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Whether no operator is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// The operator under `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&dyn FeatureOperator> {
        self.ops.get(name).map(|op| &**op as &dyn FeatureOperator)
    }

    /// Every registered name, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.ops.keys().map(String::as_str)
    }

    /// The operators that can consume `column` as their only input, ordered by name.
    #[must_use]
    pub fn candidates_for(&self, column: ColumnType) -> Vec<Candidate<'_>> {
        self.candidates_for_columns(&[column])
    }

    /// The operators whose input signature is exactly `columns`, ordered by name.
    #[must_use]
    pub fn candidates_for_columns(&self, columns: &[ColumnType]) -> Vec<Candidate<'_>> {
        if columns.is_empty() {
            return Vec::new();
        }
        self.ops
            .values()
            .filter(|op| op.inputs() == columns)
            .map(|op| Candidate {
                operator: op.name(),
                output: op.output(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ColumnType::{Boolean, Category, Integer, Number, Text};

    fn decl(name: &str, inputs: &[ColumnType], output: ColumnType) -> OperatorDecl {
        OperatorDecl::new(name, inputs.to_vec(), output)
    }

    fn registry(decls: &[OperatorDecl]) -> OperatorRegistry {
        let mut r = OperatorRegistry::new();
        for d in decls {
            r.register(d.clone())
                .expect("a fresh name with inputs registers");
        }
        r
    }

    #[test]
    fn enumeration_is_typed_and_ordered() {
        let r = registry(&[
            decl("log", &[Number], Number),
            decl("bucket", &[Number], Category),
            decl("one_hot", &[Category], Number),
            decl("text_len", &[Text], Integer),
        ]);
        // Two operators take a number; both are offered, ordered by name.
        assert_eq!(
            r.candidates_for(Number),
            vec![
                Candidate {
                    operator: "bucket",
                    output: Category
                },
                Candidate {
                    operator: "log",
                    output: Number
                },
            ]
        );
        // A category column has exactly one candidate, and its output type is the operator's.
        assert_eq!(
            r.candidates_for(Category),
            vec![Candidate {
                operator: "one_hot",
                output: Number
            }]
        );
        assert_eq!(
            r.candidates_for(Text),
            vec![Candidate {
                operator: "text_len",
                output: Integer
            }]
        );
        // Nothing is registered for a boolean column, so nothing is offered for one.
        assert!(r.candidates_for(Boolean).is_empty());
    }

    #[test]
    fn enumeration_is_deterministic_and_registration_order_is_not_part_of_it() {
        let forward = [
            decl("alpha", &[Number], Number),
            decl("beta", &[Number], Category),
            decl("gamma", &[Number], Text),
        ];
        let mut backward = forward.clone();
        backward.reverse();
        let a = registry(&forward);
        let b = registry(&backward);
        let first = a.candidates_for(Number);
        assert_eq!(
            first,
            b.candidates_for(Number),
            "registration order changed the listing"
        );
        assert_eq!(
            first,
            a.candidates_for(Number),
            "a second call changed the listing"
        );
        assert_eq!(
            first.iter().map(|c| c.operator).collect::<Vec<_>>(),
            vec!["alpha", "beta", "gamma"]
        );
    }

    #[test]
    fn a_multi_input_operator_needs_its_whole_signature() {
        let r = registry(&[
            decl("ratio", &[Number, Number], Number),
            decl("log", &[Number], Number),
        ]);
        assert_eq!(
            r.candidates_for_columns(&[Number, Number]),
            vec![Candidate {
                operator: "ratio",
                output: Number
            }]
        );
        // One number alone is not enough for the two-input operator.
        assert_eq!(
            r.candidates_for(Number),
            vec![Candidate {
                operator: "log",
                output: Number
            }]
        );
        assert!(r.candidates_for_columns(&[Number, Text]).is_empty());
        // No column, no candidate.
        assert!(r.candidates_for_columns(&[]).is_empty());
    }

    #[test]
    fn registration_refuses_duplicates_and_inputless_operators() {
        let mut r = OperatorRegistry::new();
        r.register(decl("log", &[Number], Number))
            .expect("first registration");
        assert_eq!(
            r.register(decl("log", &[Text], Text)),
            Err(RegistryError::Duplicate("log".to_string()))
        );
        assert_eq!(
            r.register(decl("constant", &[], Number)),
            Err(RegistryError::NoInputs("constant".to_string()))
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r.names().collect::<Vec<_>>(), vec!["log"]);
    }

    #[test]
    fn a_registered_operator_keeps_its_declared_signature() {
        let mut r = OperatorRegistry::new();
        assert!(r.is_empty());
        r.register(decl("bucket", &[Number], Category))
            .expect("registration");
        assert!(!r.is_empty());
        let op = r.get("bucket").expect("registered by name");
        assert_eq!(op.name(), "bucket");
        assert_eq!(op.inputs(), &[Number]);
        assert_eq!(op.output(), Category);
        assert!(r.get("missing").is_none());
    }

    #[test]
    fn the_error_names_what_was_refused() {
        let duplicate = RegistryError::Duplicate("log".to_string());
        assert_eq!(
            duplicate.to_string(),
            "operator `log` is already registered"
        );
        let no_inputs = RegistryError::NoInputs("constant".to_string());
        assert_eq!(
            no_inputs.to_string(),
            "operator `constant` reads no column, so it has no candidates"
        );
    }
}
