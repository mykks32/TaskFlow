//! Projects domain models.

use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub owner_id: Uuid,
}

#[derive(Debug, Clone)]
pub struct NewProject {
    pub name: String,
    pub owner_id: Uuid,
}
