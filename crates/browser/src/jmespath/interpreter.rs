//! Upstream: mtdowling/jmespath.php src/TreeInterpreter.php

use std::mem;

use php2rs_compatibility_tools::value::object::Closure;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, ops};

use super::parser::{From, Node};
use super::utils::{is_array, is_equal, is_object, is_truthy, slice};
use super::{functions, runtime};

/// Evaluates the nodes, with the variables of `let` in scope.
#[derive(Clone, Default)]
pub struct Interpreter {
    scope: PhpArray,
}

impl Interpreter {
    fn both(&self, nodes: &[Node; 2], value: &Value) -> Result<[Value; 2], Thrown> {
        Ok([
            self.dispatch(&nodes[0], value)?,
            self.dispatch(&nodes[1], value)?,
        ])
    }

    #[expect(clippy::too_many_lines, reason = "upstream's method, node by node")]
    pub fn dispatch(&self, node: &Node, value: &Value) -> Result<Value, Thrown> {
        Ok(match node {
            Node::Field(name) => value
                .as_array()
                .and_then(|array| array.get(name))
                .cloned()
                .unwrap_or_default(),
            Node::Subexpression(nodes) | Node::Pipe(nodes) => {
                self.dispatch(&nodes[1], &self.dispatch(&nodes[0], value)?)?
            }
            Node::Index(index) => is_array(value).map_or(Value::Null, |array| {
                let length = i64::try_from(array.len()).unwrap_or(i64::MAX);
                let index = if *index >= 0 { *index } else { *index + length };
                array.get(&Key::Int(index)).cloned().unwrap_or_default()
            }),
            Node::Projection(from, nodes) => {
                let left = self.dispatch(&nodes[0], value)?;
                let Some(left) = (match from {
                    From::Object => is_object(&left),
                    From::Array => is_array(&left),
                }) else {
                    return Ok(Value::Null);
                };
                let mut collected = Vec::new();
                for item in left.values() {
                    let result = self.dispatch(&nodes[1], item)?;
                    if !result.is_null() {
                        collected.push(result);
                    }
                }
                Value::Array(PhpArray::list(collected))
            }
            Node::Flatten(node) => {
                let value = self.dispatch(node, value)?;
                is_array(&value).map_or(Value::Null, |value| Value::Array(flatten(value)))
            }
            Node::Literal(literal) => literal.clone(),
            Node::Current => value.clone(),
            Node::Variable(name) => {
                if let Some(value) = self.scope.get(name) {
                    value.clone()
                } else {
                    let name = String::from_utf8_lossy(&name.bytes()).into_owned();
                    return Err(runtime(format!("Undefined variable: ${name}")));
                }
            }
            Node::Or(nodes) => {
                let result = self.dispatch(&nodes[0], value)?;
                if is_truthy(&result) {
                    result
                } else {
                    self.dispatch(&nodes[1], value)?
                }
            }
            Node::And(nodes) => {
                let result = self.dispatch(&nodes[0], value)?;
                if is_truthy(&result) {
                    self.dispatch(&nodes[1], value)?
                } else {
                    result
                }
            }
            Node::Not(node) => Value::Bool(!is_truthy(&self.dispatch(node, value)?)),
            Node::Let(bindings, body) => {
                let mut scope = PhpArray::new();
                for (name, node) in bindings {
                    scope.insert(name.clone(), self.dispatch(node, value)?);
                }
                scope.union(&self.scope);
                Self { scope }.dispatch(body, value)?
            }
            Node::MultiSelectList(_) | Node::MultiSelectHash(_) if value.is_null() => Value::Null,
            Node::MultiSelectList(nodes) => {
                let values: Result<Vec<_>, _> = nodes
                    .iter()
                    .map(|node| self.dispatch(node, value))
                    .collect();
                Value::Array(PhpArray::list(values?))
            }
            Node::MultiSelectHash(pairs) => {
                let mut collected = PhpArray::new();
                for (name, node) in pairs {
                    collected.insert(name.clone(), self.dispatch(node, value)?);
                }
                Value::Array(collected)
            }
            Node::Comparator(operator, nodes) => {
                let [left, right] = self.both(nodes, value)?;
                match operator.as_bytes() {
                    b"==" => Value::Bool(is_equal(&left, &right)),
                    b"!=" => Value::Bool(!is_equal(&left, &right)),
                    operator => relative_cmp(&left, &right, operator),
                }
            }
            Node::Condition(nodes) => {
                if is_truthy(&self.dispatch(&nodes[0], value)?) {
                    self.dispatch(&nodes[1], value)?
                } else {
                    Value::Null
                }
            }
            Node::Function(name, args) => {
                let args: Result<Vec<_>, _> =
                    args.iter().map(|arg| self.dispatch(arg, value)).collect();
                functions::call(&name.bytes(), &args?)?
            }
            Node::Slice([start, end, step]) => slice(value, *start, *end, *step)?,
            Node::Expref(node) => {
                let (interpreter, node) = (self.clone(), node.clone());
                Closure::throwing_object(move |arguments| {
                    interpreter.dispatch(&node, arguments.first().unwrap_or(&Value::Null))
                })
            }
        })
    }
}

/// The values of an array, with those of the lists in it in their place.
fn flatten(value: &PhpArray) -> PhpArray {
    let mut lists = Vec::new();
    let mut run = Vec::new();
    for value in value.values() {
        match value.as_array() {
            // Only merge up arrays lists and not hashes
            Some(array) if array.contains_key(&Key::Int(0)) => {
                lists.push(PhpArray::list(mem::take(&mut run)));
                lists.push(array.clone());
            }
            Some(array) if array.is_empty() => {}
            _ => run.push(value.clone()),
        }
    }
    lists.push(PhpArray::list(run));

    PhpArray::merge(&lists.iter().collect::<Vec<_>>())
}

fn relative_cmp(left: &Value, right: &Value, operator: &[u8]) -> Value {
    let number = |value: &Value| matches!(value, Value::Int(_) | Value::Float(_));
    if !number(left) || !number(right) {
        return Value::Null;
    }
    let order = ops::compare(left, right);

    Value::Bool(match operator {
        b">" => order.is_gt(),
        b">=" => order.is_ge(),
        b"<" => order.is_lt(),
        _ => order.is_le(),
    })
}
