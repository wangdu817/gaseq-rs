//! Exact signed integers and reduced rationals for certificate verification.
use std::{
    cmp::Ordering,
    fmt,
    ops::{Add, Div, Mul, Neg, Sub},
    str::FromStr,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BigInt {
    negative: bool,
    limbs: Vec<u32>,
}

impl BigInt {
    fn new(negative: bool, mut limbs: Vec<u32>) -> Self {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Self {
            negative: negative && !limbs.is_empty(),
            limbs,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }
    pub fn is_negative(&self) -> bool {
        self.negative
    }

    fn abs(&self) -> Self {
        Self {
            negative: false,
            limbs: self.limbs.clone(),
        }
    }

    fn cmp_abs(&self, other: &Self) -> Ordering {
        self.limbs
            .len()
            .cmp(&other.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }

    fn add_abs(&self, other: &Self) -> Vec<u32> {
        let len = self.limbs.len().max(other.limbs.len());
        let mut result = Vec::with_capacity(len + 1);
        let mut carry = 0;
        for i in 0..len {
            let sum = u64::from(*self.limbs.get(i).unwrap_or(&0))
                + u64::from(*other.limbs.get(i).unwrap_or(&0))
                + carry;
            result.push(sum as u32);
            carry = sum >> 32;
        }
        result.push(carry as u32);
        result
    }

    fn sub_abs(&self, other: &Self) -> Vec<u32> {
        let mut borrow = 0;
        self.limbs
            .iter()
            .enumerate()
            .map(|(i, &word)| {
                let difference =
                    i64::from(word) - i64::from(*other.limbs.get(i).unwrap_or(&0)) - borrow;
                borrow = i64::from(difference < 0);
                difference as u32
            })
            .collect()
    }

    fn shift_bit(&mut self, mut bit: u32) {
        for limb in &mut self.limbs {
            let carry = *limb >> 31;
            *limb = (*limb << 1) | bit;
            bit = carry;
        }
        if bit != 0 {
            self.limbs.push(bit);
        }
    }

    /// Unsigned quotient and remainder, with a nonzero divisor.
    fn div_rem_abs(&self, divisor: &Self) -> (Self, Self) {
        assert!(!divisor.is_zero(), "division by zero");
        if self.cmp_abs(divisor).is_lt() {
            return (Self::default(), self.abs());
        }
        if divisor.limbs.len() == 1 {
            let denominator = u64::from(divisor.limbs[0]);
            let mut quotient = self.limbs.clone();
            let mut remainder = 0;
            for limb in quotient.iter_mut().rev() {
                let numerator = (remainder << 32) | u64::from(*limb);
                *limb = (numerator / denominator) as u32;
                remainder = numerator % denominator;
            }
            return (Self::new(false, quotient), Self::from(remainder as i64));
        }
        let mut remainder = Self::default();
        let mut quotient = vec![0; self.limbs.len()];
        for (index, &word) in self.limbs.iter().enumerate().rev() {
            for bit in (0..32).rev() {
                remainder.shift_bit((word >> bit) & 1);
                if remainder.cmp_abs(divisor).is_ge() {
                    remainder = Self::new(false, remainder.sub_abs(divisor));
                    quotient[index] |= 1 << bit;
                }
            }
        }
        (Self::new(false, quotient), remainder)
    }

    pub fn gcd(&self, other: &Self) -> Self {
        let mut left = self.abs();
        let mut right = other.abs();
        while !right.is_zero() {
            let remainder = left.div_rem_abs(&right).1;
            (left, right) = (right, remainder);
        }
        left
    }

    fn decimal_power(mut power: u32) -> Self {
        let mut result = Self::from(1);
        let mut base = Self::from(10);
        while power > 0 {
            if power & 1 != 0 {
                result = &result * &base;
            }
            power >>= 1;
            if power != 0 {
                base = &base * &base;
            }
        }
        result
    }
}

impl From<i64> for BigInt {
    fn from(value: i64) -> Self {
        let abs = value.unsigned_abs();
        Self::new(value < 0, vec![abs as u32, (abs >> 32) as u32])
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, false) => self.cmp_abs(other),
            (true, true) => other.cmp_abs(self),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        }
    }
}
impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Neg for &BigInt {
    type Output = BigInt;
    fn neg(self) -> BigInt {
        BigInt::new(!self.negative, self.limbs.clone())
    }
}
impl Add for &BigInt {
    type Output = BigInt;
    fn add(self, other: Self) -> BigInt {
        if self.negative == other.negative {
            BigInt::new(self.negative, self.add_abs(other))
        } else if self.cmp_abs(other).is_ge() {
            BigInt::new(self.negative, self.sub_abs(other))
        } else {
            BigInt::new(other.negative, other.sub_abs(self))
        }
    }
}
impl Sub for &BigInt {
    type Output = BigInt;
    fn sub(self, other: Self) -> BigInt {
        self + &-other
    }
}
impl Mul for &BigInt {
    type Output = BigInt;
    fn mul(self, other: Self) -> BigInt {
        let mut result = vec![0; self.limbs.len() + other.limbs.len()];
        for (i, &left) in self.limbs.iter().enumerate() {
            let mut carry = 0;
            for (j, &right) in other.limbs.iter().enumerate() {
                let next = u64::from(result[i + j]) + u64::from(left) * u64::from(right) + carry;
                result[i + j] = next as u32;
                carry = next >> 32;
            }
            result[i + other.limbs.len()] = carry as u32;
        }
        BigInt::new(self.negative != other.negative, result)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParseNumberError;

impl fmt::Display for ParseNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid exact number")
    }
}
impl std::error::Error for ParseNumberError {}

impl FromStr for BigInt {
    type Err = ParseNumberError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let negative = value.starts_with('-');
        let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
        if digits.is_empty() || !digits.bytes().all(|ch| ch.is_ascii_digit()) {
            return Err(ParseNumberError);
        }
        let mut result = Self::default();
        for digit in digits.bytes() {
            result = &(&result * &Self::from(10)) + &Self::from(i64::from(digit - b'0'));
        }
        result.negative = negative && !result.is_zero();
        Ok(result)
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return f.write_str("0");
        }
        if self.negative {
            f.write_str("-")?;
        }
        let mut remaining = self.abs();
        let mut groups = Vec::new();
        let base = Self::from(1_000_000_000);
        while !remaining.is_zero() {
            let (quotient, remainder) = remaining.div_rem_abs(&base);
            remaining = quotient;
            groups.push(remainder.limbs.first().copied().unwrap_or(0));
        }
        write!(f, "{}", groups.pop().unwrap())?;
        for group in groups.iter().rev() {
            write!(f, "{group:09}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BigRational {
    numerator: BigInt,
    denominator: BigInt,
}

impl BigRational {
    pub fn new(numerator: BigInt, denominator: BigInt) -> Result<Self, ParseNumberError> {
        if denominator.is_zero() {
            return Err(ParseNumberError);
        }
        if numerator.is_zero() {
            return Ok(Self::from(0));
        }
        let gcd = numerator.gcd(&denominator);
        let mut reduced = numerator.div_rem_abs(&gcd).0;
        reduced.negative = numerator.negative != denominator.negative;
        Ok(Self {
            numerator: reduced,
            denominator: denominator.div_rem_abs(&gcd).0,
        })
    }

    pub fn from_f64(value: f64) -> Result<Self, ParseNumberError> {
        if !value.is_finite() {
            return Err(ParseNumberError);
        }
        format!("{value:e}").parse()
    }

    /// Convert by rounding the exact quotient to the nearest binary64, ties to even.
    pub fn to_f64(&self) -> f64 {
        fn bits(value: &BigInt) -> i64 {
            value.limbs.last().map_or(0, |top| {
                (value.limbs.len() as i64 - 1) * 32 + i64::from(32 - top.leading_zeros())
            })
        }
        fn shifted(value: &BigInt, shift: i64) -> BigInt {
            let words = (shift / 32) as usize;
            let remainder = (shift % 32) as u32;
            let mut result = vec![0; words];
            let mut carry = 0u64;
            for &limb in &value.limbs {
                let word = (u64::from(limb) << remainder) | carry;
                result.push(word as u32);
                carry = word >> 32;
            }
            result.push(carry as u32);
            BigInt::new(false, result)
        }
        let sign = u64::from(self.is_negative()) << 63;
        if self.is_zero() {
            return 0.0;
        }
        let mut exponent = bits(&self.numerator) - bits(&self.denominator);
        if exponent > 1024 {
            return f64::from_bits(sign | (0x7ff << 52));
        }
        if exponent < -1075 {
            return f64::from_bits(sign);
        }
        let below = if exponent >= 0 {
            self.numerator
                .cmp_abs(&shifted(&self.denominator, exponent))
                .is_lt()
        } else {
            shifted(&self.numerator, -exponent)
                .cmp_abs(&self.denominator)
                .is_lt()
        };
        if below {
            exponent -= 1;
        }
        let shift = 52 - exponent.max(-1022);
        let (numerator, denominator) = if shift >= 0 {
            (shifted(&self.numerator, shift), self.denominator.clone())
        } else {
            (self.numerator.abs(), shifted(&self.denominator, -shift))
        };
        let (quotient, remainder) = numerator.div_rem_abs(&denominator);
        let mut significand = quotient
            .limbs
            .iter()
            .rev()
            .fold(0u64, |value, &limb| (value << 32) | u64::from(limb));
        let halfway = shifted(&remainder, 1).cmp_abs(&denominator);
        if halfway.is_gt() || halfway.is_eq() && significand % 2 != 0 {
            significand += 1;
        }
        if exponent < -1022 {
            return f64::from_bits(sign | significand);
        }
        if significand == 1 << 53 {
            exponent += 1;
            significand >>= 1;
        }
        if exponent > 1023 {
            return f64::from_bits(sign | (0x7ff << 52));
        }
        f64::from_bits(sign | (((exponent + 1023) as u64) << 52) | (significand & ((1 << 52) - 1)))
    }

    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }
    pub fn is_negative(&self) -> bool {
        self.numerator.is_negative()
    }
    pub fn abs(&self) -> Self {
        Self {
            numerator: self.numerator.abs(),
            denominator: self.denominator.clone(),
        }
    }
    pub fn numerator(&self) -> &BigInt {
        &self.numerator
    }
    pub fn denominator(&self) -> &BigInt {
        &self.denominator
    }
}

impl From<i64> for BigRational {
    fn from(value: i64) -> Self {
        Self {
            numerator: value.into(),
            denominator: 1.into(),
        }
    }
}
impl Ord for BigRational {
    fn cmp(&self, other: &Self) -> Ordering {
        (&self.numerator * &other.denominator).cmp(&(&other.numerator * &self.denominator))
    }
}
impl PartialOrd for BigRational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Neg for &BigRational {
    type Output = BigRational;
    fn neg(self) -> BigRational {
        BigRational {
            numerator: -&self.numerator,
            denominator: self.denominator.clone(),
        }
    }
}
impl Add for &BigRational {
    type Output = BigRational;
    fn add(self, other: Self) -> BigRational {
        BigRational::new(
            &(&self.numerator * &other.denominator) + &(&other.numerator * &self.denominator),
            &self.denominator * &other.denominator,
        )
        .unwrap()
    }
}
impl Sub for &BigRational {
    type Output = BigRational;
    fn sub(self, other: Self) -> BigRational {
        self + &-other
    }
}
impl Mul for &BigRational {
    type Output = BigRational;
    fn mul(self, other: Self) -> BigRational {
        BigRational::new(
            &self.numerator * &other.numerator,
            &self.denominator * &other.denominator,
        )
        .unwrap()
    }
}
impl Div for &BigRational {
    type Output = BigRational;
    fn div(self, other: Self) -> BigRational {
        BigRational::new(
            &self.numerator * &other.denominator,
            &self.denominator * &other.numerator,
        )
        .expect("rational divisor must be nonzero")
    }
}
impl FromStr for BigRational {
    type Err = ParseNumberError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some((n, d)) = value.split_once('/') {
            return Self::new(n.parse()?, d.parse()?);
        }
        let (mantissa, exponent) = match value.split_once(['e', 'E']) {
            Some((digits, exponent)) => (
                digits,
                exponent.parse::<i32>().map_err(|_| ParseNumberError)?,
            ),
            None => (value, 0),
        };
        let (whole, fractional) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if !fractional.bytes().all(|ch| ch.is_ascii_digit()) {
            return Err(ParseNumberError);
        }
        let num: BigInt = format!("{whole}{fractional}").parse()?;
        let power =
            i64::try_from(fractional.len()).map_err(|_| ParseNumberError)? - i64::from(exponent);
        // Bound exponent-driven allocations while allowing arbitrary mantissa precision.
        if power.unsigned_abs() > 100_000 {
            return Err(ParseNumberError);
        }
        let scale = BigInt::decimal_power(power.unsigned_abs() as u32);
        if power >= 0 {
            Self::new(num, scale)
        } else {
            Self::new(&num * &scale, 1.into())
        }
    }
}
impl fmt::Display for BigRational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.numerator)?;
        if self.denominator != 1.into() {
            write!(f, "/{}", self.denominator)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_decimal_fraction_and_large_integer() {
        let a: BigRational = "-1.250e-3".parse().unwrap();
        assert_eq!(a.to_string(), "-1/800");
        let b: BigRational = "340282366920938463463374607431768211457".parse().unwrap();
        assert_eq!(&(&b * &b) / &b, b);
        assert_eq!(
            (&a + &"-1/800".parse::<BigRational>().unwrap()).to_string(),
            "-1/400"
        );
        assert!("1/0".parse::<BigRational>().is_err());
        assert!("1.2e-".parse::<BigRational>().is_err());
        assert_eq!(
            BigRational::from_f64(4.0 - 1e-13).unwrap(),
            "3.9999999999999".parse().unwrap()
        );
        assert_eq!(BigRational::from_f64(1e-300).unwrap().to_f64(), 1e-300);
    }
}
