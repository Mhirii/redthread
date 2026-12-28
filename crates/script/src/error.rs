/// Why a script can't be used. Messages never quote it, because they end up in logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("line {line}: this module or include ends up running itself. Point it somewhere else")]
    RunsItself { line: u64 },
    #[error(
        "line {line}: modules and includes are nested deeper than {limit} levels. No real test needs that"
    )]
    TooDeep { line: u64, limit: usize },
    #[error(
        "the script has more than {limit} elements once its modules and includes are followed. No real test needs that"
    )]
    TooLarge { limit: usize },
}
