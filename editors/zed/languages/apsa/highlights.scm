(line_comment) @comment
(block_comment) @comment

(string) @string
(number) @number
(boolean) @constant.builtin

[
  "namespace"
  "import"
  "struct"
  "table"
  "pk"
  "enum"
  "union"
  "service"
  "queue"
  "reserved"
  "reference"
  "to"
  "cascade"
  "index"
  "unique"
  "bucket"
  "key"
  "max"
  "rpc"
  "job"
  "throws"
  "default"
  "str"
  "vec"
] @keyword

(primitive_type) @type.builtin
(backing_type) @type.builtin

(namespace_declaration name: (dotted_name (identifier) @namespace))
(named_type (dotted_name (identifier) @type))
(generic_type (dotted_name (identifier) @type))

(struct_declaration name: (identifier) @type)
(table name: (identifier) @type)
(enum_declaration name: (identifier) @type)
(union name: (identifier) @type)
(service name: (identifier) @type)
(queue name: (identifier) @type)

(union_variant name: (identifier) @type)
(enum_variant name: (identifier) @constant)

(field name: (identifier) @property)
(reference field: (identifier) @property)
(reference key: (identifier) @property)
(index_key field: (identifier) @property)
(bucket key: (identifier) @property)
(table primary_key: (identifier) @property)

(rpc name: (identifier) @function)
(job name: (identifier) @function)
(index name: (identifier) @function)
(bucket name: (identifier) @function)

(annotation name: (identifier) @attribute)

(default_value (dotted_name (identifier) @constant))
