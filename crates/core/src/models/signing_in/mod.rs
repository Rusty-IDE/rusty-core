//! How an integration proves who the user is.

mod device_login;
mod key_sign_in;
mod login;
mod sign_in;
mod token_sign_in;

pub use device_login::DeviceLogin;
pub use key_sign_in::{KeyPlace, KeySignIn};
pub use login::{Login, LoginError, LoginStep};
pub use sign_in::{AuthHeaders, SignIn};
pub use token_sign_in::{text_in, Renewal, TokenKind, TokenSignIn};
