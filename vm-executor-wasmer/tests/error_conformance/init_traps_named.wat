;; Like init_traps, but it keeps its name section (the corpus strips it from every other module):
;; the names are chosen by the contract, and could show in the trace of the runtime error.
(module $contract_chosen_module_name
  (func $contract_chosen_function_name
    unreachable)
  (func $init
    call $contract_chosen_function_name)
  (memory 1)
  (export "memory" (memory 0))
  (export "init" (func $init)))
