fun foo(a: Int) {
    val b =
        a +
            1
    when (b) {
        1 -> bar()
        else -> baz()
    }
}
