# Security policy

## Supported versions

Maintrail is in early development. Security fixes go into a new version, so only the [latest release](https://github.com/titaosahraoui/Maintrail/releases/latest) is supported. Update to it before you report a problem, if you can.

## Report a vulnerability

Please don't describe the problem in a public issue, pull request or discussion.

1. Open the repository's [Security tab](https://github.com/titaosahraoui/Maintrail/security) and choose **Report a vulnerability**.
2. If that button isn't there, open an issue titled "Security contact request" with no details, and a maintainer will set up a private channel with you.

Include what you can of the following:

- what an attacker could do
- steps to reproduce it, ideally with a small sample project
- the version or commit you tested and your operating system
- the language servers involved, if any

You'll be credited in the fix unless you'd rather not be.

## What matters most here

Maintrail opens source code that you may not trust, so these are the most serious problems:

- **Code execution in Restricted Mode.** A project that hasn't been trusted must not be able to run code through its build scripts, procedural macros, compiler plugins or its own copy of TypeScript.
- **Access outside the project folder.** A project must not be able to make Maintrail read or write files elsewhere, for example through crafted paths or links.
- **Language server installation.** Downloads or installs that could be tampered with or redirected.

Choosing to trust a project lets its language servers run that project's code. That is what the setting does, so it isn't a vulnerability by itself.
