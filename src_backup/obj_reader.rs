use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::polymesh::PolyMesh;
use crate::triangle::Triangle;

pub fn load_obj<P: AsRef<Path>>(
    filename: P,
    transform: Mat4,
    material: Material,
) -> Result<PolyMesh, Box<dyn Error>> {
    let file = File::open(filename)?;

    let reader = BufReader::new(file);

    let mut vertices = Vec::<Vec3>::new();

    let mut normals = Vec::<Vec3>::new();

    let mut triangles = Vec::<Triangle>::new();

    for line_result in reader.lines() {
        let line = line_result?;

        let line = line.trim();

        // Ignore blank lines/comments.
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();

        if parts.is_empty() {
            continue;
        }

        match parts[0] {
            // Vertex
            "v" => {
                if parts.len() < 4 {
                    return Err("Invalid vertex line".into());
                }

                let x: f32 = parts[1].parse()?;

                let y: f32 = parts[2].parse()?;

                let z: f32 = parts[3].parse()?;

                vertices.push(Vec3::new(x, y, z));
            }

            // Vertex normal
            "vn" => {
                if parts.len() < 4 {
                    return Err("Invalid normal line".into());
                }

                let x: f32 = parts[1].parse()?;

                let y: f32 = parts[2].parse()?;

                let z: f32 = parts[3].parse()?;

                normals.push(Vec3::new(x, y, z).normalize());
            }

            // Triangle face
            "f" => {
                // f + exactly 3 vertices
                if parts.len() != 4 {
                    return Err(format!("Only triangle faces are supported: {line}").into());
                }

                let mut vertex_indices = [0usize; 3];

                let mut normal_indices = [0usize; 3];

                for i in 0..3 {
                    let (vertex_index, normal_index) = parse_face_vertex(parts[i + 1])?;

                    vertex_indices[i] = vertex_index;

                    normal_indices[i] = normal_index;
                }

                triangles.push(Triangle::new(vertex_indices, normal_indices));
            }

            // Ignore other OBJ commands:
            // o, g, s, usemtl, mtllib,
            // vt, etc.
            _ => {}
        }
    }

    if vertices.is_empty() {
        return Err("OBJ contains no vertices".into());
    }

    if normals.is_empty() {
        return Err("OBJ contains no vertex normals".into());
    }

    if triangles.is_empty() {
        return Err("OBJ contains no triangles".into());
    }

    println!(
        "Loaded OBJ: {} vertices, {} normals, {} triangles",
        vertices.len(),
        normals.len(),
        triangles.len(),
    );

    Ok(PolyMesh::new(
        vertices, normals, triangles, transform, material,
    ))
}

fn parse_face_vertex(text: &str) -> Result<(usize, usize), Box<dyn Error>> {
    // Supports:
    //
    // vertex//normal
    //
    // Example:
    // 5//2
    //
    // Also accepts:
    // vertex/texture/normal
    //
    // Texture index is ignored.

    let values: Vec<&str> = text.split('/').collect();

    if values.len() < 3 {
        return Err(format!("Face is missing a normal index: {text}").into());
    }

    let vertex_obj_index: usize = values[0].parse()?;

    let normal_text = values[values.len() - 1];

    if normal_text.is_empty() {
        return Err(format!("Face is missing a normal index: {text}").into());
    }

    let normal_obj_index: usize = normal_text.parse()?;

    // OBJ indices begin at 1.
    // Rust Vec indices begin at 0.
    if vertex_obj_index == 0 || normal_obj_index == 0 {
        return Err("OBJ indices must start at 1".into());
    }

    Ok((vertex_obj_index - 1, normal_obj_index - 1))
}
