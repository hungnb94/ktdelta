fun layout() {
    val width = 1
    // The height follows the width
    val height = width * 2
    // Both edges of the box
    val (left, right) =
        edges
            .map { it * height }
            .toPair()

    // Declarations other than properties own their comment
    fun area() = width * height
}
