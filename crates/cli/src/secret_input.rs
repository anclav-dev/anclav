//! Reading a secret: typed without echo at a terminal, else the first line of
//! stdin. Never an argument, which `ps` and the shell's history would keep.

use std::io::IsTerminal;

use anyhow::Result;

pub fn read_secret(prompt: &str) -> Result<String> {
    if std::io::stdin().is_terminal() {
        return Ok(rpassword::prompt_password(prompt)?);
    }
    let mut line = zeroize::Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut line)?;
    Ok(first_line(&line))
}

pub fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}
