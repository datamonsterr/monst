(component
  (type $env (instance
    (type $pair (tuple string string))
    (type $pairs (list $pair))
    (export "get-environment" (func (result $pairs)))
  ))
  (import "wasi:cli/environment@0.2.0" (instance $env (type $env)))
  (alias export $env "get-environment" (func $get-env))

  (core module $allocator
    (memory (export "memory") 1)
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (i32.const 4096))
  )
  (core instance $memory (instantiate $allocator))
  (alias core export $memory "memory" (core memory $data))
  (alias core export $memory "realloc" (core func $realloc))
  (core func $get-environment (canon lower (func $get-env) (memory $data) (realloc $realloc)))

  (core module $plugin
    (import "env" "memory" (memory 1))
    (import "env" "get-environment" (func $get-environment (param i32)))
    (data (i32.const 64) "@REGISTRATION@")
    (data (i32.const 256) "@OFFER@")
    (data (i32.const 512) "@EVENT@")
    (global $events (mut i32) (i32.const 0))

    (func $assert-equal
      (param $ptr i32) (param $len i32) (param $expected i32) (param $expected-len i32)
      (local $i i32)
      (if (i32.ne (local.get $len) (local.get $expected-len)) (then unreachable))
      (block $equal
        (loop $compare
          (br_if $equal (i32.ge_u (local.get $i) (local.get $len)))
          (if (i32.ne
                (i32.load8_u (i32.add (local.get $ptr) (local.get $i)))
                (i32.load8_u (i32.add (local.get $expected) (local.get $i))))
            (then unreachable))
          (local.set $i (i32.add (local.get $i) (i32.const 1)))
          (br $compare)))
    )

    (func (export "register") (param $ptr i32) (param $len i32) (result i32)
      (call $assert-equal (local.get $ptr) (local.get $len) (i32.const 256) (i32.const @OFFER_LEN@))
      (call $get-environment (i32.const 16))
      (if (i32.load (i32.const 20)) (then unreachable))
      (i32.store (i32.const 0) (i32.const 64))
      (i32.store (i32.const 4) (i32.const @REGISTRATION_LEN@))
      (i32.const 0))

    (func (export "on-event") (param $ptr i32) (param $len i32)
      (call $assert-equal (local.get $ptr) (local.get $len) (i32.const 512) (i32.const @EVENT_LEN@))
      @EVENT_BODY@)
  )
  (core instance $guest (instantiate $plugin
    (with "env" (instance
      (export "memory" (memory $data))
      (export "get-environment" (func $get-environment))))))
  (func (export "register") (param "request" string) (result string)
    (canon lift (core func $guest "register") (memory $data) (realloc $realloc)))
  (func (export "on-event") (param "event" string)
    (canon lift (core func $guest "on-event") (memory $data) (realloc $realloc)))
)
