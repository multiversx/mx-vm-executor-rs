;; An exported function whose name has a character other than letters, digits and underscore: a
;; dash. Unlike `|` (see invalid_export_name_pipe), it does not corrupt the list of names that the VM
;; checks.
(module
  (func $init)
  (func $bad)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init))
  (export "bad-name" (func $bad)))
