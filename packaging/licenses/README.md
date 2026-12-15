# Standard license texts

Some Rust crates name their license in `Cargo.toml` but publish no license
file. For those, [`crate-licenses.py`](../crate-licenses.py) gives the
standard text of each license they name, from this folder. The texts come
unchanged from the `text` folder of the
[SPDX License List data](https://github.com/spdx/license-list-data),
version 3.29.0.

When a new crate publishes no license file under a license missing here,
`crate-licenses.py` stops with an error that names the license: add its
text from the same place, as `<SPDX identifier>.txt`.
