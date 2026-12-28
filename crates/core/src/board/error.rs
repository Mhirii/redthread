use super::Seq;

/// Why a change was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpError {
    /// Also for an item that is private to someone else, so that nobody learns it exists.
    #[error("there is no such item")]
    NotFound,
    #[error("this actor can't do this")]
    NotAllowed,
    #[error("only a person can replace what a person entered")]
    EnteredByAPerson,
    #[error("there is nothing to do")]
    Empty,
    #[error("this ID is already in use")]
    IdInUse,
    #[error("this doesn't apply to this kind of item")]
    WrongKind,

    #[error("a required text is empty")]
    EmptyText,
    #[error("a text is too long")]
    TextTooLong,
    #[error("the impact is above 100")]
    ImpactTooHigh,
    #[error("lines start at 1 and run forwards")]
    WrongLines,
    #[error("a stroke leaves the drawing")]
    PointOutside,
    #[error("the drawing has too many points")]
    TooManyPoints,
    #[error("a query needs a run")]
    QueryWithoutRun,

    #[error("evidence is in no problem, and every card is in one")]
    WrongHome,
    #[error("a hypothesis or root cause needs a run")]
    NoRun,
    #[error("the time left out must be in one of the card's runs")]
    LeftOutOfAnotherRun,
    #[error("a new card starts open and unanswered")]
    AlreadyDecided,
    #[error("a problem can't be merged into itself")]
    MergedIntoItself,

    #[error("a problem can't be private")]
    PrivateProblem,
    #[error("something private needs an owner")]
    PrivateWithoutOwner,
    #[error("only who added an item can make it private")]
    AddedBySomeoneElse,
    #[error("a person has to check it first")]
    NotVerified,
    #[error("it has to be confirmed first")]
    NotConfirmed,
    #[error("both cards have to be public first")]
    CardsNotPublic,
    #[error("it is already public")]
    AlreadyPublic,

    #[error("this link can't join these two items")]
    PairNotAllowed,
    #[error("a link can't join an item to itself")]
    LinkToItself,
    #[error("these items are already linked this way")]
    DuplicateLink,
    #[error("the causes would form a circle")]
    Circle,
    #[error("a symptom recurs in another run")]
    SameRun,

    #[error("a proposal can't hold this change")]
    NotInAProposal,
    #[error("a proposal can't decide on a card it adds")]
    DecidesItsOwnCard,
    #[error("a request to publish needs a reason, an impact and what happens if it stays hidden")]
    IncompletePublishRequest,
    #[error("the proposal was written from a position the board hasn't reached")]
    FromTheFuture,
    #[error("the proposal was already decided")]
    AlreadyDecidedProposal,
    #[error("something the proposal touches has changed since")]
    Stale,

    #[error("a paragraph can only rest on proven cards its readers can see")]
    UnprovenCard,

    #[error("the log is damaged at position {}", .0.0)]
    Damaged(Seq),
}
